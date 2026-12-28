//! Catalogue data returned by sources and stored by the engine.

use serde::{Deserialize, Serialize};

use crate::ids::{AlbumId, ArtistId, PlaylistId, SourceId, TrackId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_ms: Option<u64>,
    /// Position in its album, when known. Never the position in a playlist.
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u16>,
    /// Links the same recording across sources. Not unique: compilations reuse ISRCs.
    pub isrc: Option<String>,
    pub artwork: Vec<Artwork>,
    /// From tags (TBPM/tmpo) or analysis. Raw value; half/double matching is the engine's job.
    pub bpm: Option<f32>,
    /// Integrated loudness offset in dB as reported by the source (YouTube reports this),
    /// used by the loudness filter. Positive = louder than reference.
    pub loudness_db: Option<f32>,
    pub explicit: bool,
}

impl Track {
    /// "Artist A, Artist B" for display and filenames.
    pub fn artist_line(&self) -> String {
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Largest artwork, or the one closest above `min_px` if given.
    pub fn best_artwork(&self, min_px: Option<u32>) -> Option<&Artwork> {
        best_artwork(&self.artwork, min_px)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistRef {
    pub id: Option<ArtistId>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumRef {
    pub id: Option<AlbumId>,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artwork {
    /// `https://…` for remote, `file://…` for local/embedded art extracted to cache.
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

pub fn best_artwork(art: &[Artwork], min_px: Option<u32>) -> Option<&Artwork> {
    let size = |a: &Artwork| a.width.unwrap_or(0).max(a.height.unwrap_or(0));
    match min_px {
        Some(min) => art
            .iter()
            .filter(|a| size(a) >= min)
            .min_by_key(|a| size(a))
            .or_else(|| art.iter().max_by_key(|a| size(a))),
        None => art.iter().max_by_key(|a| size(a)),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub id: AlbumId,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub year: Option<u16>,
    pub track_count: Option<u32>,
    pub artwork: Vec<Artwork>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: ArtistId,
    pub name: String,
    pub artwork: Vec<Artwork>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: PlaylistId,
    pub title: String,
    pub owner: Option<String>,
    pub description: Option<String>,
    pub track_count: Option<u32>,
    pub artwork: Vec<Artwork>,
    /// Opaque change marker from the source (etag, modified time, hash of ids).
    /// Lets the downloader skip unchanged playlists without listing every track.
    pub revision: Option<String>,
}

/// Opaque token for the next page. Only the source that issued it can read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Continuation(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// `None` = last page.
    pub next: Option<Continuation>,
}

impl<T> Page<T> {
    pub fn last(items: Vec<T>) -> Self {
        Self { items, next: None }
    }
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            next: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Tracks,
    Albums,
    Artists,
    Playlists,
    /// Playlists made by other listeners rather than by the service. Many more, about
    /// far more specific things. A source without them answers as for `Playlists`.
    ListenerPlaylists,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub text: String,
    pub kind: SearchKind,
    /// From a previous page of the same query; `None` for the first page.
    pub continuation: Option<Continuation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SearchItem {
    Track(Track),
    Album(Album),
    Artist(Artist),
    Playlist(Playlist),
}

/// A row on the home page: charts, new releases, a mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    /// Stable per source, e.g. `ytmusic:top-songs`, so the UI can keep its place.
    pub id: String,
    pub title: String,
    pub items: Vec<SearchItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlbumDetails {
    pub album: Album,
    pub tracks: Page<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtistDetails {
    pub artist: Artist,
    pub top_tracks: Vec<Track>,
    pub albums: Page<Album>,
    /// Artists the source calls similar, best first. Empty when it doesn't know.
    #[serde(default)]
    pub similar: Vec<Artist>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub body: LyricsBody,
    /// Attribution the provider requires us to show, e.g. "Source: LyricFind".
    pub attribution: Option<String>,
    pub provider: SourceId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "lines", rename_all = "snake_case")]
pub enum LyricsBody {
    Plain(String),
    Synced(Vec<LyricLine>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: u64,
    pub text: String,
}

/// Whether a source can serve requests right now. Cheap to read; sources update
/// it themselves and the engine re-reads it before resolving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Availability {
    Available,
    /// Needs the network and the device is offline. The queue skips the track or
    /// swaps in a downloaded copy.
    Offline,
    /// Configured but not usable (folder missing, logged out, extractor broken).
    Degraded {
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(w: u32) -> Artwork {
        Artwork {
            url: format!("https://x/{w}"),
            width: Some(w),
            height: Some(w),
        }
    }

    #[test]
    fn best_artwork_picks_smallest_above_minimum() {
        let a = [art(60), art(226), art(544), art(1200)];
        assert_eq!(best_artwork(&a, Some(300)).unwrap().width, Some(544));
        assert_eq!(best_artwork(&a, Some(5000)).unwrap().width, Some(1200));
        assert_eq!(best_artwork(&a, None).unwrap().width, Some(1200));
        assert!(best_artwork(&[], None).is_none());
    }
}
