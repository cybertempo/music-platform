use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::{AlbumId, ArtistId, PlaylistId, SourceId, TrackId};
use crate::model::*;

/// What a source can do, so the UI hides actions instead of showing errors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCapabilities {
    pub search: bool,
    pub albums: bool,
    pub artists: bool,
    pub playlists: bool,
    pub radio: bool,
    pub lyrics: bool,
    /// Tracks can be saved for offline use through the download manager.
    pub downloadable: bool,
    pub requires_network: bool,
}

/// A catalogue: YouTube Music, local folders, a Navidrome server, ...
///
/// A source only *describes* music. Turning a [`TrackId`] into playable bytes is a
/// [`crate::StreamResolver`]'s job, because extractors break on their own schedule
/// (rustypipe browses fine but its streams 403; yt-dlp/NewPipe stream fine).
/// Downloading is the engine's job: resolve, fetch in chunks, tag, place.
///
/// Rules for implementors:
/// * Every method must be cancel-safe: the engine cancels by dropping the future.
/// * Return [`Error::Unsupported`] for anything not in [`SourceCapabilities`];
///   the provided defaults already do.
/// * Every returned id must belong to [`MusicSource::id`].
#[async_trait]
pub trait MusicSource: Send + Sync + 'static {
    fn id(&self) -> &SourceId;
    fn display_name(&self) -> &str;
    fn capabilities(&self) -> SourceCapabilities;
    /// Cheap, non-blocking. See [`Availability`].
    fn availability(&self) -> Availability {
        Availability::Available
    }

    async fn track(&self, id: &TrackId) -> Result<Track>;

    async fn search(&self, _query: &SearchQuery) -> Result<Page<SearchItem>> {
        Err(Error::unsupported("search"))
    }
    /// Rows for the home page (charts, new releases). Sources without one say
    /// unsupported and are left out.
    async fn home(&self) -> Result<Vec<Shelf>> {
        Err(Error::unsupported("home"))
    }
    async fn album(&self, _id: &AlbumId) -> Result<AlbumDetails> {
        Err(Error::unsupported("album"))
    }
    async fn album_tracks(&self, _id: &AlbumId, _next: &Continuation) -> Result<Page<Track>> {
        Err(Error::unsupported("album_tracks"))
    }
    async fn artist(&self, _id: &ArtistId) -> Result<ArtistDetails> {
        Err(Error::unsupported("artist"))
    }
    async fn playlist(&self, _id: &PlaylistId) -> Result<Playlist> {
        Err(Error::unsupported("playlist"))
    }
    async fn playlist_tracks(
        &self,
        _id: &PlaylistId,
        _next: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        Err(Error::unsupported("playlist_tracks"))
    }
    /// Endless auto-queue seeded from a track.
    async fn radio(&self, _seed: &TrackId, _next: Option<&Continuation>) -> Result<Page<Track>> {
        Err(Error::unsupported("radio"))
    }
    /// `Ok(None)` = the source supports lyrics but has none for this track.
    async fn lyrics(&self, _id: &TrackId) -> Result<Option<Lyrics>> {
        Err(Error::unsupported("lyrics"))
    }
}
