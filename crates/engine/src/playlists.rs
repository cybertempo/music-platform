//! The listener's playlists: their own, online ones they keep, and the ones linked behind
//! the queue. Also what "don't suggest this" does to the queue.

use music_core::{
    Artwork, EngineEvent, Error, Feature, Playlist, PlaylistId, Result, Track, TrackId,
};
use music_library::{BlockId, BlockTarget, LIBRARY_SOURCE, Library, PlaylistEntryId};

use crate::commands::{MAX_COLLECTION_TRACKS, PlaylistView, timed};
use crate::playlist_edit::PlaylistGroup;
use crate::{Engine, lock};

/// Deleted playlists can be brought back for this long.
const KEEP_DELETED_MS: i64 = 30 * 86_400_000;

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryEntry {
    /// `None` in an online playlist: only the listener's own can be edited.
    pub id: Option<PlaylistEntryId>,
    pub track: Track,
}

/// A playlist in the library.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryPlaylistView {
    pub playlist: Playlist,
    /// Made in this app, so it can be edited.
    pub own: bool,
    pub revision: u64,
    pub entries: Vec<LibraryEntry>,
    pub groups: Vec<PlaylistGroup>,
}

fn is_own(id: &PlaylistId) -> bool {
    id.source().as_str() == LIBRARY_SOURCE
}

// ---- the library's playlists ----------------------------------------------------------

impl Engine {
    /// The library, for editing playlists. Refused when the feature is off.
    pub fn playlist_library(&self) -> Result<&Library> {
        if self.has(Feature::Playlists) {
            Ok(self.library())
        } else {
            Err(Error::unsupported("playlists"))
        }
    }

    /// The listener's own playlists, then the online ones they keep, oldest first. One
    /// that can't be read is left out rather than hiding the rest.
    pub fn library_playlists(&self) -> Result<Vec<LibraryPlaylistView>> {
        let lib = self.playlist_library()?;
        let own = lib.playlists()?.into_iter().map(|s| s.id);
        let ids: Vec<PlaylistId> = own.chain(lib.followed_playlists()?).collect();
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.library_playlist(id)
                    .inspect_err(|e| tracing::warn!(error = %e, %id, "playlist unreadable"))
                    .ok()
            })
            .collect())
    }

    /// One playlist of the library, as stored.
    pub fn library_playlist(&self, id: &PlaylistId) -> Result<LibraryPlaylistView> {
        let lib = self.playlist_library()?;
        if !is_own(id) {
            let f = lib
                .followed_playlist(id)?
                .ok_or_else(|| Error::not_found("playlist"))?;
            return Ok(LibraryPlaylistView {
                playlist: f.playlist,
                own: false,
                revision: 0,
                groups: Vec::new(),
                entries: f
                    .tracks
                    .into_iter()
                    .map(|track| LibraryEntry { id: None, track })
                    .collect(),
            });
        }
        let p = lib.playlist(id)?;
        let groups = self.groups_of(&p);
        let entries: Vec<LibraryEntry> = p
            .entries
            .into_iter()
            .filter_map(|(id, _, track)| {
                Some(LibraryEntry {
                    id: Some(id),
                    track: track?,
                })
            })
            .collect();
        Ok(LibraryPlaylistView {
            playlist: Playlist {
                id: p.summary.id,
                title: p.summary.title,
                owner: None,
                description: Some(p.summary.description).filter(|d| !d.is_empty()),
                track_count: Some(entries.len() as u32),
                artwork: cover(entries.iter().map(|e| &e.track)),
                revision: Some(p.summary.revision.to_string()),
            },
            own: true,
            revision: p.summary.revision,
            entries,
            groups,
        })
    }

    /// Makes a playlist, with songs in it if there are any. All of them are looked up
    /// first, so a song that can't be found doesn't leave half a playlist behind.
    pub async fn create_playlist(&self, title: &str, tracks: &[TrackId]) -> Result<PlaylistId> {
        let lib = self.playlist_library()?;
        let mut songs = Vec::with_capacity(tracks.len());
        for t in tracks {
            songs.push(self.track(t).await?);
        }
        let id = lib.create_playlist(title)?;
        if !songs.is_empty() {
            lib.add_to_playlist(&id, &songs, 0)?;
        }
        Ok(id)
    }

    /// Adds songs to one of the listener's playlists and returns their entries.
    pub async fn add_to_playlist(
        &self,
        id: &PlaylistId,
        tracks: &[TrackId],
        expected: u64,
    ) -> Result<Vec<PlaylistEntryId>> {
        let lib = self.playlist_library()?;
        let mut songs = Vec::with_capacity(tracks.len());
        for t in tracks {
            songs.push(self.track(t).await?);
        }
        Ok(lib.add_to_playlist(id, &songs, expected)?.0)
    }

    /// Keeps an online playlist in the library. It goes on following the source.
    pub async fn follow_playlist(&self, id: &PlaylistId) -> Result<()> {
        let lib = self.playlist_library()?;
        if is_own(id) {
            return Err(Error::invalid("this playlist is already yours"));
        }
        let v = self.playlist(id).await?;
        lib.follow_playlist(&v.playlist, &v.tracks)
    }

    /// Copies a playlist, own or online, into a new one that can be edited.
    pub async fn duplicate_playlist(&self, id: &PlaylistId) -> Result<PlaylistId> {
        let lib = self.playlist_library()?;
        if is_own(id) {
            let copy = lib.duplicate_playlist(id)?;
            self.copy_groups(id, &copy)?;
            return Ok(copy);
        }
        let v = self.playlist(id).await?;
        let copy = lib.create_playlist(&v.playlist.title)?;
        if let Some(d) = &v.playlist.description {
            lib.set_playlist_description(&copy, d)?;
        }
        lib.add_to_playlist(&copy, &v.tracks, 0)?;
        Ok(copy)
    }

    /// At start-up: playlists deleted long ago go for good.
    pub(crate) fn purge_playlists(&self) {
        if let Err(e) = self.library().purge_deleted_playlists(KEEP_DELETED_MS) {
            tracing::warn!(error = %e, "couldn't clear old deleted playlists");
        }
    }
}

fn cover<'a>(mut tracks: impl Iterator<Item = &'a Track>) -> Vec<Artwork> {
    tracks
        .find(|t| !t.artwork.is_empty())
        .map(|t| t.artwork.clone())
        .unwrap_or_default()
}

// ---- playing them ---------------------------------------------------------------------

impl Engine {
    /// One of the listener's own playlists, or `None` for any other ID.
    pub(crate) fn own_playlist(&self, id: &PlaylistId) -> Result<Option<PlaylistView>> {
        if !is_own(id) {
            return Ok(None);
        }
        let v = self.library_playlist(id)?;
        let mut tracks: Vec<Track> = v.entries.into_iter().map(|e| e.track).collect();
        let truncated = tracks.len() > MAX_COLLECTION_TRACKS;
        tracks.truncate(MAX_COLLECTION_TRACKS);
        Ok(Some(PlaylistView {
            playlist: v.playlist,
            tracks,
            truncated,
        }))
    }

    /// The stored copy of an online playlist that is in the library.
    pub(crate) fn followed_playlist(&self, id: &PlaylistId) -> Option<PlaylistView> {
        let v = self.library_playlist(id).ok()?;
        Some(PlaylistView {
            playlist: v.playlist,
            tracks: v.entries.into_iter().map(|e| e.track).collect(),
            truncated: false,
        })
    }

    /// Updates the stored copy, if the listener keeps this playlist.
    pub(crate) fn refresh_followed(&self, v: &PlaylistView) {
        let kept = || -> Result<()> {
            let lib = self.library();
            // One that came incomplete doesn't replace more songs with fewer.
            let less = |stored: &PlaylistView| v.truncated && v.tracks.len() < stored.tracks.len();
            if lib.followed_playlist(&v.playlist.id)?.is_some()
                && !self
                    .followed_playlist(&v.playlist.id)
                    .is_some_and(|s| less(&s))
            {
                lib.follow_playlist(&v.playlist, &v.tracks)?;
            }
            Ok(())
        };
        if let Err(e) = kept() {
            tracing::warn!(error = %e, "couldn't store a playlist's songs");
        }
    }

    /// Links a playlist to play after the queue and the ones linked before it.
    pub async fn link_playlist(&self, id: &PlaylistId) -> Result<u64> {
        if !self.has(Feature::LinkedPlaylists) {
            return Err(Error::unsupported("linking playlists"));
        }
        let playlist = if is_own(id) {
            self.library_playlist(id)?.playlist
        } else {
            match timed(self.source_for(id.source())?.playlist(id)).await {
                Ok(p) => p,
                Err(e) => self.followed_playlist(id).ok_or(e)?.playlist,
            }
        };
        self.edit_queue(|q| q.link_playlist(None, playlist))
    }

    /// Loads linked playlists until the queue has `low_water` more of the listener's songs
    /// or none are left. One that is gone or empty is dropped with a notice; after any
    /// other failure it stays linked, to be tried again.
    pub(crate) async fn load_linked(&self, low_water: usize) -> Result<()> {
        // Shared with radio, so nothing is fetched twice or added in the wrong order.
        let _turn = self.inner.radio.lock().await;
        loop {
            let next = {
                let q = lock(&self.inner.queue);
                q.linked_playlists()
                    .first()
                    .filter(|_| q.wants_linked(low_water))
                    .cloned()
            };
            let Some(next) = next else {
                return Ok(());
            };
            let title = &next.playlist.title;
            let songs = match timed(self.playlist_songs(&next.playlist.id)).await {
                Ok(songs) => songs,
                Err(e @ (Error::NotFound { .. } | Error::Unavailable { .. })) => {
                    tracing::info!(error = %e, "dropping a linked playlist");
                    Vec::new()
                }
                Err(e) => return Err(e),
            };
            if songs.is_empty() {
                self.emit(EngineEvent::Warning {
                    message: format!(
                        "\u{201c}{title}\u{201d} has no songs to play, so it was skipped"
                    ),
                });
            }
            self.remember(&songs);
            let groups = self.group_songs(&next.playlist.id);
            let revision = {
                let mut q = lock(&self.inner.queue);
                q.load_linked(next.id, songs, &groups);
                q.revision()
            };
            self.emit(EngineEvent::QueueUpdated { revision });
            self.sync_preload();
            self.save_session();
        }
    }
}

// ---- what not to suggest ----------------------------------------------------------------

impl Engine {
    /// Never suggests this song again, in any version. Upcoming suggestions of it leave the queue.
    pub fn block_track(&self, id: &TrackId) -> Result<BlockId> {
        let block = self.library().block(BlockTarget::Track(id.clone()))?;
        self.drop_unwanted();
        Ok(block)
    }

    /// Suggests this song and its artists less often. It leaves the upcoming suggestions,
    /// and stays out of them for some days. While a moment is on it counts only in that
    /// moment, for as long as that lasts, and nothing about it is kept after.
    pub async fn dislike(&self, id: &TrackId) -> Result<()> {
        if !self.has(Feature::Dislikes) {
            return Err(Error::unsupported("disliking songs"));
        }
        let t = self.track(id).await?;
        if !self.dislike_in_moment(id)? {
            self.library().dislike(&t)?;
        }
        self.drop_unwanted();
        Ok(())
    }

    /// Takes a dislike back, in the moment that is on and for good.
    pub fn undislike(&self, id: &TrackId) -> Result<()> {
        self.undislike_in_moment(id)?;
        self.library().undislike(id)
    }

    /// The songs that count as disliked now: with those of the moment that is on.
    pub fn disliked(&self) -> Result<Vec<TrackId>> {
        let mut all = self.moment_dislikes();
        for id in self.library().disliked()? {
            if !all.contains(&id) {
                all.push(id);
            }
        }
        Ok(all)
    }

    /// Likes a song, also when a moment is on. It takes back a dislike.
    pub async fn like(&self, id: &TrackId) -> Result<()> {
        let t = self.track(id).await?;
        self.undislike_in_moment(id)?;
        self.library().like(&t)
    }

    /// Takes a like back, however the song was liked: also as another upload of the same
    /// recording.
    pub async fn unlike(&self, id: &TrackId) -> Result<()> {
        if let Some(t) = self.known(id).await {
            self.remember(&[t]);
        }
        self.library().unlike(id)
    }

    /// Those of `ids` that show as liked: liked themselves, or as another upload of the same
    /// recording. Songs the app has no details of are left out.
    pub async fn liked_among(&self, ids: &[TrackId]) -> Result<Vec<TrackId>> {
        if self.library().liked()?.is_empty() {
            return Ok(vec![]);
        }
        let mut tracks = Vec::with_capacity(ids.len());
        for id in ids {
            tracks.extend(self.known(id).await);
        }
        self.library().liked_among(&tracks)
    }

    /// A track's details if they are on this device. Files in the music folders are only in
    /// the library once they were played.
    async fn known(&self, id: &TrackId) -> Option<Track> {
        if let Ok(Some(t)) = self.library().track(id) {
            return Some(t);
        }
        let source = self.inner.registry.source(id.source())?;
        if source.capabilities().requires_network {
            return None;
        }
        source.track(id).await.ok()
    }

    fn drop_unwanted(&self) {
        let blocked = self.blocked();
        let any = lock(&self.inner.queue)
            .snapshot()
            .entries
            .iter()
            .any(|e| blocked.blocks(&e.track));
        if !any {
            return;
        }
        let dropped = self.edit_queue(|q| {
            q.drop_suggestions(|t| blocked.blocks(t));
            Ok(())
        });
        if let Err(e) = dropped {
            tracing::warn!(error = %e, "couldn't take suggestions out of the queue");
        }
    }
}
