use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::ids::PlaylistId;
use crate::model::{Continuation, Page, Playlist, Track};

/// A track described by text, for playlists that don't come from a catalogue:
/// AI mixes, imported `.m3u`, playlists copied from another service.
/// The engine resolves it against enabled sources (ISRC first, then fuzzy match).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackQuery {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub isrc: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaylistEntry {
    Track(Track),
    Unresolved(TrackQuery),
}

/// Supplies playlists that aren't owned by a [`crate::MusicSource`]: AI daily mixes
/// from the hub, smart playlists, imported files.
#[async_trait]
pub trait PlaylistProvider: Send + Sync + 'static {
    fn id(&self) -> &str;
    async fn playlists(&self, next: Option<&Continuation>) -> Result<Page<Playlist>>;
    async fn entries(
        &self,
        id: &PlaylistId,
        next: Option<&Continuation>,
    ) -> Result<Page<PlaylistEntry>>;
}
