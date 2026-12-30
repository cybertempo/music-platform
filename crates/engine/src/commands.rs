//! The UI's catalogue and transport commands: search across sources, find a track
//! by ID, play a list of tracks, go back.
//!
//! Search results are written to the library's track table, so a later "play this"
//! only needs the ID: the UI never sends whole track records back.

use std::time::Duration;

use std::sync::Arc;

use music_core::{
    AlbumDetails, AlbumId, ArtistDetails, ArtistId, Continuation, Error, Feature, MusicSource,
    Page, PlaybackState, PlayerCommand, Playlist, PlaylistId, Result, SearchItem, SearchQuery,
    Shelf, SourceId, Track, TrackId,
};

use crate::steps::Plan;
use crate::{Advance, Engine, ShuffleMode, lock};

/// A slow source must not hold up the others' results.
pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(15);

/// "Previous" restarts the song instead when it has played longer than this.
pub const RESTART_THRESHOLD_MS: u64 = 3_000;

/// How long one album, artist or playlist page may take before we give up.
pub const BROWSE_TIMEOUT: Duration = Duration::from_secs(20);
/// All pages of one album or playlist together. What has arrived by then is shown.
pub const COLLECTION_TIMEOUT: Duration = Duration::from_secs(60);

/// Most tracks read for one album or playlist. Bounds memory and time for huge
/// playlists; the rest can be loaded on demand later.
pub const MAX_COLLECTION_TRACKS: usize = 1_000;

/// A playlist with its tracks (up to [`MAX_COLLECTION_TRACKS`]).
#[derive(Debug, Clone)]
pub struct PlaylistView {
    pub playlist: Playlist,
    pub tracks: Vec<Track>,
    /// More tracks exist than were read.
    pub truncated: bool,
}

/// Songs per personal shelf ("Recently played", "Liked songs").
pub const PERSONAL_SHELF_LEN: usize = 20;

/// The home page: personal shelves first, then each source's.
#[derive(Debug, Clone, Default)]
pub struct HomeView {
    pub shelves: Vec<Shelf>,
    /// Sources whose shelves couldn't be loaded, and why.
    pub failures: Vec<(SourceId, Error)>,
}

/// One source's answer to a search.
#[derive(Debug, Clone)]
pub struct SourceResults {
    pub source: SourceId,
    pub result: std::result::Result<Page<SearchItem>, Error>,
}

impl Engine {
    /// Searches every source that can, at the same time. Each source answers on its
    /// own, so one failing (offline, bot-checked) still shows the others' results.
    /// With `only`, asks just that source (used for "load more").
    pub async fn search(&self, query: &SearchQuery, only: Option<&SourceId>) -> Vec<SourceResults> {
        let sources: Vec<_> = self
            .inner
            .registry
            .sources()
            .filter(|s| s.capabilities().search)
            .filter(|s| only.is_none_or(|id| s.id() == id))
            .cloned()
            .collect();
        let mut set = tokio::task::JoinSet::new();
        for (i, s) in sources.into_iter().enumerate() {
            let query = query.clone();
            set.spawn(async move {
                let result = match tokio::time::timeout(SEARCH_TIMEOUT, s.search(&query)).await {
                    Ok(r) => r,
                    Err(_) => Err(Error::Network {
                        message: format!("{} took too long to answer", s.display_name()),
                    }),
                };
                (
                    i,
                    SourceResults {
                        source: s.id().clone(),
                        result,
                    },
                )
            });
        }
        let mut done = Vec::new();
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(r) => done.push(r),
                Err(e) => tracing::warn!(error = %e, "a search task failed"),
            }
        }
        // Keep the registry's (stable) order, so results don't jump around.
        done.sort_by_key(|(i, _)| *i);
        let results: Vec<SourceResults> = done.into_iter().map(|(_, r)| r).collect();
        let tracks: Vec<Track> = results
            .iter()
            .filter_map(|r| r.result.as_ref().ok())
            .flat_map(|p| p.items.iter())
            .filter_map(|i| match i {
                SearchItem::Track(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        self.remember(&tracks);
        results
    }

    /// Stores tracks so they can be played or shown by ID later.
    pub fn remember(&self, tracks: &[Track]) {
        if tracks.is_empty() {
            return;
        }
        if let Err(e) = self.inner.library.upsert_tracks(tracks) {
            tracing::warn!(error = %e, "couldn't store track details");
        }
    }

    /// A track's details: from the library if known, otherwise from its source.
    pub async fn track(&self, id: &TrackId) -> Result<Track> {
        if let Some(t) = self.inner.library.track(id)? {
            return Ok(t);
        }
        let src = self
            .inner
            .registry
            .source(id.source())
            .ok_or_else(|| Error::NotFound {
                what: format!("source {}", id.source()),
            })?
            .clone();
        let t = src.track(id).await?;
        self.remember(std::slice::from_ref(&t));
        Ok(t)
    }

    /// Replaces the queue with `ids` and plays the one at `start`. Tracks that can't
    /// be found are left out; it fails only if none can.
    pub async fn play_tracks(&self, ids: &[TrackId], start: usize) -> Result<()> {
        if ids.is_empty() {
            return Err(Error::invalid("nothing to play"));
        }
        let start = if start < ids.len() { start } else { 0 };
        let request = self.request_pick();
        self.end_old_moment();
        // A moment that follows the listener's picks wants the song they tapped, not the
        // list around it.
        let mut picking = self.moment_follows_picks();
        let turn = loop {
            let (ids, start) = if picking {
                (&ids[start..=start], 0)
            } else {
                (ids, start)
            };
            let mut tracks = Vec::with_capacity(ids.len());
            // Which of `tracks` to start with. A place in the list, not an ID: the same
            // song can be in it twice. If that one can't be found, it's the next one that
            // can.
            let mut first = None;
            for (i, id) in ids.iter().enumerate() {
                match self.track(id).await {
                    Ok(t) => {
                        if i >= start && first.is_none() {
                            first = Some(tracks.len());
                        }
                        tracks.push(t);
                    }
                    Err(e) => tracing::warn!(track = %id, error = %e, "left out of the queue"),
                }
            }
            if tracks.is_empty() {
                return Err(Error::NotFound {
                    what: "any of these tracks".into(),
                });
            }
            self.mark_new_entries();
            // One queue edit that claims playback too: a separate "current changed, play
            // it" here raced the explicit play, and the first song could win over the one
            // that was tapped.
            let mut q = lock(&self.inner.queue);
            if !self.is_latest(request) {
                return Ok(()); // The listener chose something else meanwhile.
            }
            if self.moment_follows_picks() != picking {
                // Such a moment started or ended meanwhile.
                picking = !picking;
                continue;
            }
            let added = if picking {
                self.pick_in_moment(&mut q, &tracks)?
            } else {
                q.clear(None)?;
                Vec::new()
            };
            let shuffle = q.snapshot().shuffle;
            let entries = q.append(tracks);
            let first = first
                .and_then(|i| entries.get(i))
                .or(entries.first())
                .copied()
                .ok_or_else(|| Error::internal("queue is empty after adding tracks"))?;
            q.set_current(first)?;
            if !added.is_empty() {
                q.append(added);
            }
            // Shuffle stays on for the new collection; the tapped song plays first.
            if shuffle != ShuffleMode::Off {
                q.set_shuffle(None, shuffle, crate::now_unix_ms())?;
            }
            break self.claim(&mut q, first, request)?;
        };
        self.load(turn).await
    }

    /// Restarts the song after a few seconds of play, otherwise goes to the previous
    /// entry (or restarts when there is none).
    pub async fn previous(&self) -> Result<()> {
        self.end_old_moment();
        let decision = self.decide(|q, p| match q.peek_previous() {
            Some(entry)
                if p.position_ms <= RESTART_THRESHOLD_MS || p.state == PlaybackState::Idle =>
            {
                let r = p.request();
                p.land(r);
                Some(Plan::Follow(Advance::RestorePrevious {
                    entry: Some(entry),
                    position_ms: 0,
                }))
            }
            _ => {
                self.send(PlayerCommand::Seek { position_ms: 0 });
                None
            }
        });
        match decision {
            Some(d) => self.carry_out(d).await,
            None => Ok(()),
        }
    }
}

impl Engine {
    pub(crate) fn source_for(&self, id: &SourceId) -> Result<Arc<dyn MusicSource>> {
        self.inner
            .registry
            .source(id)
            .cloned()
            .ok_or_else(|| Error::NotFound {
                what: format!("source {id}"),
            })
    }

    /// An album and all its tracks. The tracks are remembered, so they can be
    /// played by ID.
    pub async fn album(&self, id: &AlbumId) -> Result<AlbumDetails> {
        let src = self.source_for(id.source())?;
        let mut details = timed(src.album(id)).await?;
        let mut next = details.tracks.next.take();
        let mut pages = Pages::new();
        while let Some(token) = next {
            let enough = details.tracks.items.len() >= MAX_COLLECTION_TRACKS;
            if enough || !pages.goes_on(details.tracks.items.len(), &token) {
                details.tracks.next = Some(token);
                break;
            }
            let page = timed(src.album_tracks(id, &token)).await?;
            details.tracks.items.extend(page.items);
            next = page.next;
        }
        details.tracks.items.truncate(MAX_COLLECTION_TRACKS);
        self.remember(&details.tracks.items);
        Ok(details)
    }

    /// An artist's page: top tracks (remembered) and the first page of albums.
    pub async fn artist(&self, id: &ArtistId) -> Result<ArtistDetails> {
        let src = self.source_for(id.source())?;
        let details = timed(src.artist(id)).await?;
        self.remember(&details.top_tracks);
        Ok(details)
    }

    /// A playlist and its tracks, up to [`MAX_COLLECTION_TRACKS`].
    pub async fn playlist(&self, id: &PlaylistId) -> Result<PlaylistView> {
        if let Some(own) = self.own_playlist(id)? {
            return Ok(own);
        }
        match self.source_playlist(id).await {
            Ok(v) => {
                self.refresh_followed(&v);
                Ok(v)
            }
            Err(e) => match self.followed_playlist(id) {
                Some(v) => {
                    tracing::info!(error = %e, "using the stored copy of a playlist");
                    Ok(v)
                }
                None => Err(e),
            },
        }
    }

    async fn source_playlist(&self, id: &PlaylistId) -> Result<PlaylistView> {
        let src = self.source_for(id.source())?;
        let playlist = timed(src.playlist(id)).await?;
        let (tracks, truncated) = playlist_songs(src.as_ref(), id, MAX_COLLECTION_TRACKS).await?;
        self.remember(&tracks);
        Ok(PlaylistView {
            playlist,
            tracks,
            truncated,
        })
    }
}

/// Whether the pages of a list get anywhere. A source can keep answering with a next page
/// and never finish, so a list ends when a page comes round again, when a few in a row
/// bring nothing new, or when it has taken [`COLLECTION_TIMEOUT`].
struct Pages {
    seen: std::collections::HashSet<String>,
    started: tokio::time::Instant,
    items: usize,
    without_news: usize,
}

/// Empty pages in a row before a list is taken to be stuck. One or two do happen, when all
/// songs on a page were removed.
const MAX_EMPTY_PAGES: usize = 3;

impl Pages {
    fn new() -> Self {
        Self {
            seen: Default::default(),
            started: tokio::time::Instant::now(),
            items: 0,
            without_news: 0,
        }
    }

    /// Whether to fetch the page behind `token`, with `items` there so far.
    fn goes_on(&mut self, items: usize, token: &Continuation) -> bool {
        self.without_news = if items > self.items {
            0
        } else {
            self.without_news + 1
        };
        self.items = items;
        self.seen.insert(token.0.clone())
            && self.without_news < MAX_EMPTY_PAGES
            && self.started.elapsed() < COLLECTION_TIMEOUT
    }
}

/// The songs of a playlist, up to `max`, and whether some are missing. Fails, so it can be
/// tried again, if the source kept the list going without giving a single song.
pub(crate) async fn playlist_songs(
    src: &dyn MusicSource,
    id: &PlaylistId,
    max: usize,
) -> Result<(Vec<Track>, bool)> {
    let mut tracks = Vec::new();
    let mut next: Option<Continuation> = None;
    let mut pages = Pages::new();
    loop {
        let page = timed(src.playlist_tracks(id, next.as_ref())).await?;
        tracks.extend(page.items);
        let Some(token) = page.next else { break };
        if tracks.len() >= max || !pages.goes_on(tracks.len(), &token) {
            if tracks.is_empty() {
                return Err(Error::Network {
                    message: "the source never sent the playlist's songs".into(),
                });
            }
            tracks.truncate(max);
            return Ok((tracks, true));
        }
        next = Some(token);
    }
    let truncated = tracks.len() > max;
    tracks.truncate(max);
    Ok((tracks, truncated))
}

/// Runs one source call with [`BROWSE_TIMEOUT`].
pub(crate) async fn timed<T>(f: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(BROWSE_TIMEOUT, f)
        .await
        .unwrap_or_else(|_| {
            Err(Error::Network {
                message: "the source took too long to answer".into(),
            })
        })
}

impl Engine {
    /// The home page: songs picked for the listener, their own songs (these work
    /// offline), more picks, then each source's shelves. Everything loads in parallel,
    /// and one source failing (offline, bot-checked) leaves the rest.
    pub async fn home(&self) -> HomeView {
        let online = async {
            if self.has(Feature::HomeSuggestions) {
                self.source_shelves().await
            } else {
                Default::default()
            }
        };
        let (picks, (sources, failures)) = tokio::join!(self.picks(), online);

        let mut shelves = Vec::new();
        shelves.extend(picks.mix);
        let recent = self.recently_played();
        if !recent.is_empty() {
            shelves.push(personal("recent", "Recently played", recent));
        }
        let liked = self.liked_tracks();
        if !liked.is_empty() {
            shelves.push(personal("liked", "Liked songs", liked));
        }
        shelves.extend(picks.more);
        shelves.extend(sources);
        HomeView { shelves, failures }
    }

    /// While a moment is on, its songs take the place of "Made for you".
    async fn picks(&self) -> crate::taste::Recommended {
        let (moment, mut picks) = tokio::join!(self.moment_shelf(), self.recommended());
        if moment.is_some() {
            picks.mix = moment;
        }
        picks
    }

    /// Each source's own rows (charts, new releases), and the sources that failed.
    pub(crate) async fn source_shelves(&self) -> (Vec<Shelf>, Vec<(SourceId, Error)>) {
        let (mut rows, mut failures) = (Vec::new(), Vec::new());
        let sources: Vec<_> = self.inner.registry.sources().cloned().collect();
        let mut set = tokio::task::JoinSet::new();
        for (i, s) in sources.into_iter().enumerate() {
            set.spawn(async move { (i, s.id().clone(), timed(s.home()).await) });
        }
        let mut done = Vec::new();
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(r) => done.push(r),
                Err(e) => tracing::warn!(error = %e, "a home task failed"),
            }
        }
        done.sort_by_key(|(i, ..)| *i);
        let blocked = self.blocked();
        for (_, source, result) in done {
            match result {
                Ok(mut shelves) => {
                    for s in &mut shelves {
                        s.items.retain(|i| match i {
                            SearchItem::Track(t) => !blocked.blocks(t),
                            SearchItem::Artist(a) => !blocked.blocks_artist(&a.id),
                            _ => true,
                        });
                    }
                    shelves.retain(|s| !s.items.is_empty());
                    let tracks: Vec<Track> = shelves
                        .iter()
                        .flat_map(|s| s.items.iter())
                        .filter_map(|i| match i {
                            SearchItem::Track(t) => Some(t.clone()),
                            _ => None,
                        })
                        .collect();
                    self.remember(&tracks);
                    rows.extend(shelves);
                }
                Err(Error::Unsupported { .. }) => {}
                Err(e) => failures.push((source, e)),
            }
        }
        (rows, failures)
    }

    /// Most recent first, each song once. Without the blocked ones: choosing a song here
    /// plays the row, and that must not bring them up.
    fn recently_played(&self) -> Vec<Track> {
        let history = match self.inner.library.history(None, 200) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(error = %e, "couldn't read the listening history");
                return Vec::new();
            }
        };
        let blocked = self.banned();
        let mut seen = std::collections::HashSet::new();
        history
            .into_iter()
            .filter(|h| seen.insert(h.event.track.clone()))
            .filter_map(|h| self.inner.library.track(&h.event.track).ok().flatten())
            .filter(|t| !blocked.blocks(t))
            .take(PERSONAL_SHELF_LEN)
            .collect()
    }

    fn liked_tracks(&self) -> Vec<Track> {
        self.inner
            .library
            .liked()
            .unwrap_or_default()
            .iter()
            .filter_map(|id| self.inner.library.track(id).ok().flatten())
            .take(PERSONAL_SHELF_LEN)
            .collect()
    }
}

pub(crate) fn personal(id: &str, title: &str, tracks: Vec<Track>) -> Shelf {
    Shelf {
        id: format!("me:{id}"),
        title: title.into(),
        items: tracks.into_iter().map(SearchItem::Track).collect(),
    }
}
