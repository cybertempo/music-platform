//! The listener's taste: the first-launch setup, and the home rows made from it.
//!
//! `music-recommend` decides; this file fetches what it needs from the sources and
//! keeps the answers in the library, so home opens fast and still works offline.

use std::collections::HashMap;
use std::time::Duration;

use music_core::{
    Album, Artist, ArtistDetails, ArtistId, Error, Feature, Result, SearchItem, SearchKind,
    SearchQuery, Shelf, Track, TrackId,
};
use music_library::BlockFilter;
use music_recommend::weights::{DISLIKED_ARTIST_SKIP, DISLIKED_ONE_DAY_IN, DISLIKED_REST_DAYS};
use music_recommend::{Candidate, LANGUAGES, Language, SetupStatus, Signals, Taste, language, mix};
use serde::{Serialize, de::DeserializeOwned};

use crate::commands::{PERSONAL_SHELF_LEN, personal};
use crate::{Engine, lock, now_unix_ms};

const TASTE_KEY: &str = "taste";
/// Stored lookups (the library's `enrichment` table).
const ARTIST_PAGE: &str = "artist_page";
const LANGUAGE_SONGS: &str = "language_songs";

pub(crate) const DAY_MS: u64 = 86_400_000;
/// Stored artist pages and language lists are looked up again after this long. Older
/// ones still serve when the lookup fails.
const FRESH_MS: u64 = DAY_MS;
/// One lookup's limit. Shorter than for a page the listener opened: home waits on these.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(8);

/// Songs in "Made for you".
pub const MIX_LEN: usize = 25;
/// Most artists offered in the setup before any search.
pub const MAX_SUGGESTED_ARTISTS: usize = 48;
/// With fewer than this, similar artists fill the grid.
const FEW_ARTISTS: usize = 10;
/// Artists a day's rows are built from: the most loved ones, then others in turn.
const ALWAYS_USED: usize = 3;
const USED_PER_DAY: usize = 8;
const ARTIST_POOL: usize = 40;
/// Similar artists whose songs may enter the mix.
const NEW_ARTISTS: usize = 6;
const LANGUAGE_ROWS: usize = 3;
const PLAYLISTS_PER_LANGUAGE: usize = 3;
const SONGS_PER_LANGUAGE: usize = 120;
const HISTORY_READ: u32 = 300;

// ---- setup ------------------------------------------------------------------------

impl Engine {
    /// What the listener told us. Unreadable settings count as "not asked yet".
    pub fn taste(&self) -> Taste {
        self.library()
            .setting(TASTE_KEY)
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "couldn't read the taste settings");
                None
            })
            .unwrap_or_default()
    }

    fn change_taste(&self, change: impl FnOnce(&mut Taste)) -> Result<()> {
        let _turn = lock(&self.inner.taste);
        let mut t = self.taste();
        change(&mut t);
        self.library().set_setting(TASTE_KEY, &t)
    }

    fn setup_on(&self) -> Result<()> {
        if self.has(Feature::TasteSetup) {
            Ok(())
        } else {
            Err(Error::unsupported("taste setup"))
        }
    }

    /// Replaces the chosen languages. Unknown codes are refused.
    pub fn set_taste_languages(&self, codes: Vec<String>) -> Result<()> {
        self.setup_on()?;
        if let Some(bad) = codes.iter().find(|c| language(c).is_none()) {
            return Err(Error::invalid(format!("unknown language {bad:?}")));
        }
        let mut unique: Vec<String> = Vec::with_capacity(codes.len());
        for c in codes {
            if !unique.contains(&c) {
                unique.push(c);
            }
        }
        self.change_taste(|t| t.languages = unique)
    }

    /// Adds or removes a favourite artist.
    pub fn set_taste_artist(&self, artist: Artist, on: bool) -> Result<()> {
        self.setup_on()?;
        self.change_taste(|t| {
            let at = t.artists.iter().position(|a| a.id == artist.id);
            match (at, on) {
                (None, true) => t.artists.push(artist),
                (Some(i), false) => {
                    t.artists.remove(i);
                }
                _ => {}
            }
        })
    }

    /// Ends the setup. Skipping it again after it was once done keeps it done.
    pub fn end_taste_setup(&self, skipped: bool) -> Result<()> {
        self.setup_on()?;
        self.change_taste(|t| {
            if !skipped {
                t.status = SetupStatus::Done;
            } else if t.status == SetupStatus::Needed {
                t.status = SetupStatus::Skipped;
            }
        })
    }

    /// How much of "Made for you" is familiar, in percent.
    pub fn set_familiar_percent(&self, percent: u8) -> Result<()> {
        if !self.has(Feature::Recommendations) {
            return Err(Error::unsupported("recommendations"));
        }
        if percent > 100 {
            return Err(Error::invalid("the share must be 0 to 100"));
        }
        self.change_taste(|t| t.familiar_percent = percent)
    }

    /// Artists to offer: popular ones in the chosen languages, or the charts' when no
    /// language is chosen or nothing is found. Fails only if nothing could be loaded.
    pub async fn suggested_artists(&self) -> Result<Vec<Artist>> {
        self.setup_on()?;
        let blocked = self.blocked();
        let mut lists = Vec::new();
        let mut first_err = None;
        for r in self.language_songs(&self.taste().languages).await {
            match r {
                (_, Ok(songs)) => lists.push(songs),
                (_, Err(e)) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        let mut found = music_recommend::popular_artists(&lists, MAX_SUGGESTED_ARTISTS);
        if found.is_empty() {
            match self.chart_artists().await {
                Ok(a) => found = a,
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        if (1..FEW_ARTISTS).contains(&found.len()) {
            // Some languages have few playlists: fill up with artists like the ones found.
            let first = found.iter().take(3).map(|a| a.id.clone()).collect();
            for a in similar_to(&self.artist_pages(first).await) {
                if found.iter().all(|f| f.id != a.id) {
                    found.push(a);
                }
            }
        }
        found.retain(|a| !blocked.blocks_artist(&a.id));
        match first_err {
            Some(e) if found.is_empty() => Err(e),
            _ => Ok(found),
        }
    }

    async fn chart_artists(&self) -> Result<Vec<Artist>> {
        let (shelves, mut failures) = self.source_shelves().await;
        let found: Vec<Artist> = shelves
            .into_iter()
            .flat_map(|s| s.items)
            .filter_map(|i| match i {
                SearchItem::Artist(a) => Some(a),
                _ => None,
            })
            .take(MAX_SUGGESTED_ARTISTS)
            .collect();
        match failures.pop() {
            Some((_, e)) if found.is_empty() => Err(e),
            _ => Ok(found),
        }
    }

    /// Artists similar to one the listener picked.
    pub async fn similar_artists(&self, id: &ArtistId) -> Result<Vec<Artist>> {
        self.setup_on()?;
        let blocked = self.blocked();
        let mut similar = self.artist_page(id).await?.similar;
        similar.retain(|a| a.id != *id && !blocked.blocks_artist(&a.id));
        Ok(similar)
    }

    /// An artist's name and photo. A favourite saved with a song cover gets the photo.
    pub async fn artist_photo(&self, id: &ArtistId) -> Result<Artist> {
        self.setup_on()?;
        let photo = self.artist_page(id).await?.artist;
        if !photo.artwork.is_empty()
            && self
                .taste()
                .artists
                .iter()
                .any(|a| a.id == *id && a.artwork != photo.artwork)
        {
            self.change_taste(|t| {
                if let Some(a) = t.artists.iter_mut().find(|a| a.id == *id) {
                    a.artwork.clone_from(&photo.artwork);
                }
            })?;
        }
        Ok(photo)
    }
}

// ---- stored lookups ---------------------------------------------------------------

impl Engine {
    /// The stored answer while it is fresh, otherwise a new one. If looking it up
    /// fails, an old answer is better than none.
    async fn stored<T: Serialize + DeserializeOwned>(
        &self,
        kind: &str,
        key: &str,
        fetch: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let old = self.library().enrichment::<T>(kind, key).unwrap_or(None);
        let old = match old {
            Some((Some(v), at)) => {
                let age = now_unix_ms().saturating_sub(at.max(0) as u64);
                if age < FRESH_MS {
                    return Ok(v);
                }
                Some(v)
            }
            _ => None,
        };
        let new = tokio::time::timeout(LOOKUP_TIMEOUT, fetch)
            .await
            .unwrap_or_else(|_| {
                Err(Error::Network {
                    message: "the source took too long to answer".into(),
                })
            });
        match (new, old) {
            (Ok(v), _) => {
                if let Err(e) = self.library().set_enrichment(kind, key, Some(&v)) {
                    tracing::warn!(error = %e, kind, "couldn't store a lookup");
                }
                Ok(v)
            }
            (Err(e), Some(v)) => {
                tracing::info!(error = %e, kind, key, "using an older answer");
                Ok(v)
            }
            (Err(e), None) => Err(e),
        }
    }

    async fn artist_page(&self, id: &ArtistId) -> Result<ArtistDetails> {
        let src = self.source_for(id.source())?;
        self.stored(ARTIST_PAGE, &id.to_string(), src.artist(id))
            .await
    }

    /// Several artists' pages at once, in the order asked, without the failed ones.
    async fn artist_pages(&self, ids: Vec<ArtistId>) -> Vec<ArtistDetails> {
        let got = in_parallel(ids, |id| {
            let me = self.clone();
            async move { me.artist_page(&id).await }
        })
        .await;
        got.into_iter()
            .filter_map(|r| {
                r.inspect_err(|e| tracing::info!(error = %e, "an artist page didn't load"))
                    .ok()
            })
            .collect()
    }

    /// Popular songs in each language, from the first source that finds any.
    async fn language_songs(
        &self,
        codes: &[String],
    ) -> Vec<(&'static Language, Result<Vec<Track>>)> {
        let langs: Vec<_> = LANGUAGES
            .iter()
            .filter(|l| codes.iter().any(|c| c == l.code))
            .collect();
        let songs = in_parallel(langs.clone(), |l| {
            let me = self.clone();
            async move {
                me.stored(LANGUAGE_SONGS, l.code, me.fetch_language_songs(l))
                    .await
            }
        })
        .await;
        let mut out: Vec<_> = langs.into_iter().zip(songs).collect();
        // The order they were picked in.
        out.sort_by_key(|(l, _)| codes.iter().position(|c| c == l.code));
        out
    }

    async fn fetch_language_songs(&self, l: &Language) -> Result<Vec<Track>> {
        let mut last_err = Error::NotFound {
            what: format!("{} songs", l.name),
        };
        let sources = self.registry().sources().filter(|s| {
            let c = s.capabilities();
            c.search && c.playlists
        });
        for src in sources {
            let query = SearchQuery {
                text: l.query.into(),
                kind: SearchKind::Playlists,
                continuation: None,
            };
            let found = match src.search(&query).await {
                Ok(p) => p.items,
                Err(e) => {
                    last_err = e;
                    continue;
                }
            };
            let lists: Vec<_> = found
                .into_iter()
                .filter_map(|i| match i {
                    SearchItem::Playlist(p) => Some(p),
                    _ => None,
                })
                .collect();
            // Prefer the ones named after the language; a search also returns others.
            let (named, other): (Vec<_>, Vec<_>) =
                lists.into_iter().partition(|p| l.names(&p.title));
            let chosen = if named.is_empty() { other } else { named };
            let pages = in_parallel(
                chosen
                    .into_iter()
                    .take(PLAYLISTS_PER_LANGUAGE)
                    .collect::<Vec<_>>(),
                |p| {
                    let src = src.clone();
                    async move { src.playlist_tracks(&p.id, None).await }
                },
            )
            .await;
            let mut lists = Vec::new();
            for p in pages {
                match p {
                    Ok(p) => lists.push(p.items),
                    Err(e) => last_err = e,
                }
            }
            let songs = take_turns(lists, SONGS_PER_LANGUAGE, |t| t.id.clone());
            if !songs.is_empty() {
                return Ok(songs);
            }
        }
        Err(last_err)
    }

    /// What must not be suggested now: blocked songs and artists, and the disliked songs
    /// whose day it isn't. Only automatic suggestions are filtered, never what the listener
    /// queues. If it can't be read they go on unfiltered rather than stopping.
    pub(crate) fn blocked(&self) -> BlockFilter {
        let mut filter = self.banned();
        if !self.has(Feature::Dislikes) {
            return filter;
        }
        let now = now_unix_ms();
        let resting = self.library().disliked_since().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "couldn't read the dislikes");
            Vec::new()
        });
        let resting = (resting.into_iter())
            .filter(|(id, at)| disliked_rests(id, (*at).max(0) as u64, now))
            .map(|(id, _)| id);
        // In a moment they stay out for as long as it lasts.
        for id in resting.chain(self.moment_dislikes()) {
            let details = self.library().track(&id).ok().flatten();
            filter.add_track(id, details.as_ref());
        }
        filter
    }

    /// Only what the listener never wants suggested, at any time.
    pub(crate) fn banned(&self) -> BlockFilter {
        self.library().block_filter().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "couldn't read the blocks");
            BlockFilter::default()
        })
    }

    /// Radio's share of "less like this": which songs to leave out because the listener
    /// dislikes more of their artists' songs than they like. Not for the artists of `seed`,
    /// which the listener is playing.
    pub(crate) fn thin_out_disliked(&self, seed: &Track) -> impl Fn(&Track) -> bool + use<> {
        let artists = |t: &Track| -> Vec<ArtistId> {
            t.artists.iter().filter_map(|a| a.id.clone()).collect()
        };
        let mut against: HashMap<ArtistId, i32> = HashMap::new();
        if self.has(Feature::Dislikes) {
            let mut count = |ids: Result<Vec<TrackId>>, by: i32| {
                for t in ids.unwrap_or_default() {
                    if let Ok(Some(t)) = self.library().track(&t) {
                        for a in artists(&t) {
                            *against.entry(a).or_default() += by;
                        }
                    }
                }
            };
            let disliked = self.library().disliked().unwrap_or_default();
            if !disliked.is_empty() {
                count(Ok(disliked), 1);
                count(self.library().liked(), -1);
            }
        }
        for a in artists(seed) {
            against.remove(&a);
        }
        let day = now_unix_ms() / DAY_MS;
        move |t| {
            artists(t)
                .iter()
                .any(|a| against.get(a).is_some_and(|n| *n > 0))
                && todays_number(&t.id, day).is_multiple_of(DISLIKED_ARTIST_SKIP)
        }
    }
}

/// Whether a song disliked at `at` stays out of the suggestions today.
fn disliked_rests(id: &TrackId, at: u64, now: u64) -> bool {
    now.saturating_sub(at) < DISLIKED_REST_DAYS * DAY_MS
        || !todays_number(id, now / DAY_MS).is_multiple_of(DISLIKED_ONE_DAY_IN)
}

/// A number that stays the same for a song all day, also after a restart.
fn todays_number(id: &TrackId, day: u64) -> u64 {
    // FNV-1a.
    let bytes = id
        .to_string()
        .into_bytes()
        .into_iter()
        .chain(day.to_le_bytes());
    let h = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    h ^ (h >> 32)
}

// ---- home rows --------------------------------------------------------------------

/// Home rows made for the listener. `mix` goes first on the page; `more` after their own
/// songs.
#[derive(Default)]
pub(crate) struct Recommended {
    pub mix: Option<Shelf>,
    pub more: Vec<Shelf>,
}

impl Engine {
    /// Nothing for a listener we know nothing about, or when the feature is off.
    pub(crate) async fn recommended(&self) -> Recommended {
        if !self.has(Feature::Recommendations) {
            return Recommended::default();
        }
        let taste = self.taste();
        let blocked = self.blocked();
        let (signals, own) = self.signals(&taste);
        let day = now_unix_ms() / DAY_MS;

        let used = todays_artists(
            signals
                .top_artists()
                .into_iter()
                .filter(|a| !blocked.blocks_artist(a) && self.has_artist_pages(a))
                .take(ARTIST_POOL)
                .collect(),
            day,
        );
        let (pages, languages) = tokio::join!(
            self.artist_pages(used),
            self.language_songs(&taste.languages)
        );
        let similar: Vec<Artist> = similar_to(&pages)
            .into_iter()
            .filter(|a| !signals.knows_artist(&a.id) && !signals.turned_down(&a.id))
            .filter(|a| !blocked.blocks_artist(&a.id))
            .collect();
        let new_pages = self
            .artist_pages(
                similar
                    .iter()
                    .take(NEW_ARTISTS)
                    .map(|a| a.id.clone())
                    .collect(),
            )
            .await;
        let languages: Vec<(&Language, Vec<Track>)> = languages
            .into_iter()
            .filter_map(|(l, r)| Some((l, r.ok()?)))
            .map(|(l, mut songs)| {
                songs.retain(|t| !blocked.blocks(t));
                (l, songs)
            })
            .collect();

        let lists = pages
            .iter()
            .chain(&new_pages)
            .map(|p| &p.top_tracks)
            .chain(languages.iter().map(|(_, s)| s));
        let candidates: Vec<Candidate> = lists
            .flat_map(|l| l.iter().enumerate())
            // Their own songs come in no order of merit.
            .chain(own.iter().map(|t| (0, t)))
            .filter(|(_, t)| !blocked.blocks(t))
            .map(|(rank, t)| Candidate {
                track: t.clone(),
                rank,
            })
            .collect();
        // Their own songs alone would only repeat "Recently played".
        let found_more = !pages.is_empty() || languages.iter().any(|(_, s)| !s.is_empty());
        let mut out = Recommended::default();
        if found_more {
            let songs = mix(candidates, &signals, taste.familiar_percent, day, MIX_LEN);
            if !songs.is_empty() {
                self.remember(&songs);
                out.mix = Some(personal("mix", "Made for you", songs));
            }
        }

        let year = (1970.0 + now_unix_ms() as f64 / DAY_MS as f64 / 365.2425) as u16;
        let albums = new_albums(&pages, year);
        let artists: Vec<_> = similar.into_iter().take(PERSONAL_SHELF_LEN).collect();
        out.more = vec![
            Shelf {
                id: "me:new-from-artists".into(),
                title: "New from your artists".into(),
                items: albums.into_iter().map(SearchItem::Album).collect(),
            },
            Shelf {
                id: "me:similar-artists".into(),
                title: "Artists you might like".into(),
                items: artists.into_iter().map(SearchItem::Artist).collect(),
            },
        ];
        for (l, songs) in languages.into_iter().take(LANGUAGE_ROWS) {
            let songs: Vec<_> = songs.into_iter().take(PERSONAL_SHELF_LEN).collect();
            self.remember(&songs);
            out.more.push(personal(
                &format!("language-{}", l.code),
                &format!("Popular in {}", l.name),
                songs,
            ));
        }
        out.more.retain(|s| !s.items.is_empty());
        out
    }

    fn has_artist_pages(&self, a: &ArtistId) -> bool {
        self.registry()
            .source(a.source())
            .is_some_and(|s| s.capabilities().artists)
    }

    /// "Made for you", empty when nothing is known or the feature is off.
    pub(crate) async fn made_for_you(&self) -> Vec<Track> {
        let row = self.recommended().await.mix;
        row.into_iter()
            .flat_map(|s| s.items)
            .filter_map(|i| match i {
                SearchItem::Track(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    /// The listener's picks, likes and plays, and the songs behind them.
    pub(crate) fn signals(&self, taste: &Taste) -> (Signals, Vec<Track>) {
        let mut s = Signals::default();
        for a in &taste.artists {
            s.picked(&a.id);
        }
        let mut own = Vec::new();
        for id in self.library().liked().unwrap_or_default() {
            if let Ok(Some(t)) = self.library().track(&id) {
                s.liked(&t);
                own.push(t);
            }
        }
        let disliked = if self.has(Feature::Dislikes) {
            self.library().disliked().unwrap_or_default()
        } else {
            vec![]
        };
        for id in disliked {
            if let Ok(Some(t)) = self.library().track(&id) {
                s.disliked(&t);
            }
        }
        let now = now_unix_ms();
        let mut seen: HashMap<_, Option<Track>> = HashMap::new();
        for h in self
            .library()
            .history(None, HISTORY_READ)
            .unwrap_or_default()
        {
            let t = seen
                .entry(h.event.track.clone())
                .or_insert_with_key(|id| self.library().track(id).ok().flatten());
            if let Some(t) = t {
                let ago = now.saturating_sub(h.event.played_at.max(0) as u64);
                s.played(t, ago as f64 / DAY_MS as f64);
            }
        }
        own.extend(seen.into_values().flatten());
        own.sort_by(|a, b| a.id.cmp(&b.id));
        own.dedup_by(|a, b| a.id == b.id);
        (s, own)
    }
}

/// The most loved artists every day, and the others in turn, so twenty favourites all
/// get their day without loading twenty pages at once.
fn todays_artists(mut loved: Vec<ArtistId>, day: u64) -> Vec<ArtistId> {
    if loved.len() > USED_PER_DAY {
        let rest = &mut loved[ALWAYS_USED..];
        let turn = USED_PER_DAY - ALWAYS_USED;
        let shift = (day as usize).wrapping_mul(turn) % rest.len();
        rest.rotate_left(shift);
        loved.truncate(USED_PER_DAY);
    }
    loved
}

/// Artists similar to the pages' artists; the ones similar to several come first.
fn similar_to(pages: &[ArtistDetails]) -> Vec<Artist> {
    let lists: Vec<Vec<Artist>> = pages.iter().map(|p| p.similar.clone()).collect();
    let mut count: HashMap<ArtistId, usize> = HashMap::new();
    for a in lists.iter().flatten() {
        *count.entry(a.id.clone()).or_default() += 1;
    }
    let mut out = take_turns(lists, usize::MAX, |a| a.id.clone());
    out.sort_by_key(|a| std::cmp::Reverse(count[&a.id]));
    out
}

/// This and last year's albums, newest first, at most two per artist.
fn new_albums(pages: &[ArtistDetails], year: u16) -> Vec<Album> {
    let recent = pages
        .iter()
        .map(|p| {
            let mut a: Vec<_> = p
                .albums
                .items
                .iter()
                .filter(|a| a.year.is_some_and(|y| y + 1 >= year))
                .cloned()
                .collect();
            a.sort_by_key(|a| std::cmp::Reverse(a.year));
            a.truncate(2);
            a
        })
        .collect();
    let mut out = take_turns(recent, PERSONAL_SHELF_LEN, |a| a.id.clone());
    out.sort_by_key(|a| std::cmp::Reverse(a.year));
    out
}

/// One from each list in turn, each item once.
fn take_turns<T, K: Eq + std::hash::Hash>(
    lists: Vec<Vec<T>>,
    limit: usize,
    key: impl Fn(&T) -> K,
) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    while !lists.is_empty() {
        lists.retain_mut(|l| match l.next() {
            Some(x) => {
                if out.len() < limit && seen.insert(key(&x)) {
                    out.push(x);
                }
                true
            }
            None => false,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Runs `f` on every item at once and returns the results in the items' order. Dropping
/// the returned future stops them all.
pub(crate) async fn in_parallel<A, T, F>(items: Vec<A>, f: impl Fn(A) -> F) -> Vec<Result<T>>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let n = items.len();
    let mut set = tokio::task::JoinSet::new();
    for (i, item) in items.into_iter().enumerate() {
        let work = f(item);
        set.spawn(async move { (i, work.await) });
    }
    let mut out: Vec<Result<T>> = (0..n)
        .map(|_| Err(Error::internal("a lookup stopped unexpectedly")))
        .collect();
    while let Some(done) = set.join_next().await {
        match done {
            Ok((i, r)) => out[i] = r,
            Err(e) => tracing::warn!(error = %e, "a lookup failed"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_favourite_gets_its_day() {
        let all: Vec<ArtistId> = (0..20).map(|i| format!("t:{i}").parse().unwrap()).collect();
        let mut seen = std::collections::HashSet::new();
        for day in 0..17 {
            let today = todays_artists(all.clone(), day);
            assert_eq!(today.len(), USED_PER_DAY);
            assert_eq!(today[..ALWAYS_USED], all[..ALWAYS_USED]);
            seen.extend(today);
        }
        assert_eq!(seen.len(), 20);
        assert_eq!(todays_artists(all[..2].to_vec(), 9), all[..2]);
    }
    #[test]
    fn a_disliked_song_rests_and_then_comes_up_now_and_then() {
        let id: TrackId = "t:x".parse().unwrap();
        let at = 100 * DAY_MS;
        let out = |day: u64| disliked_rests(&id, at, at + day * DAY_MS);
        assert!((0..DISLIKED_REST_DAYS).all(out));
        let back = (DISLIKED_REST_DAYS..507).filter(|d| !out(*d)).count();
        assert!(
            (60..140).contains(&back),
            "about one day in five, got {back}"
        );
        // Songs disliked together don't all come back on the same day.
        let ids = (0..50).map(|i| format!("t:{i}").parse().unwrap());
        let today = ids.filter(|i| !disliked_rests(i, 0, at)).count();
        assert!((2..25).contains(&today), "{today}");
    }
}
