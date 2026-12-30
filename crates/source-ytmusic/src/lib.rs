//! # source-ytmusic
//!
//! The YouTube Music catalogue: search, albums, artists, playlists, radio and
//! lyrics, through rustypipe. It only *describes* music: audio comes from the
//! `ytdlp` (desktop) or `newpipe` (Android) resolvers, because rustypipe's own
//! stream URLs 403 since Dec 2026.
//!
//! Track IDs are `ytmusic:<11-char video id>`, the same IDs both resolvers handle.
//! Album IDs are YouTube Music browse IDs (`MPREb_…`), artist IDs channel IDs
//! (`UC…`), playlist IDs playlist IDs (`PL…`, `RDCLAK…`, `VL…`).

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::path::PathBuf;

use async_trait::async_trait;
use music_core::{
    Album, AlbumDetails, AlbumId, AlbumRef, Artist, ArtistDetails, ArtistId, ArtistRef, Artwork,
    Continuation, Error, Lyrics, LyricsBody, MusicSource, Page, Playlist, PlaylistId, Result,
    SearchItem, SearchKind, SearchQuery, Shelf, SourceCapabilities, SourceId, Track, TrackId,
    UnavailableReason,
};
use rustypipe::client::{RustyPipe, RustyPipeQuery};
use rustypipe::error::{Error as RpError, ExtractionError, UnavailabilityReason};
use rustypipe::model::paginator::{ContinuationEndpoint, Paginator};
use rustypipe::model::richtext::ToPlaintext;
use rustypipe::model::{AlbumItem, ArtistItem, MusicPlaylistItem, Thumbnail, TrackItem, TrackType};
use serde::{Deserialize, Serialize};

pub const SOURCE_ID: &str = "ytmusic";

pub struct YtMusicSource {
    id: SourceId,
    rp: RustyPipe,
}

impl YtMusicSource {
    /// `storage_dir` keeps rustypipe's small cache (client versions) between runs.
    /// Put it under the app's cache directory, never in the repo.
    pub fn new(storage_dir: impl Into<PathBuf>) -> Result<Self> {
        let rp = RustyPipe::builder()
            .storage_dir(storage_dir.into())
            .build()
            .map_err(map_err)?;
        Ok(Self {
            id: source_id(),
            rp,
        })
    }

    fn q(&self) -> RustyPipeQuery {
        self.rp.query()
    }
}

fn source_id() -> SourceId {
    // A constant that passes SourceId's rules; covered by a test.
    SourceId::new(SOURCE_ID).unwrap_or_else(|_| unreachable!("valid source id"))
}

#[async_trait]
impl MusicSource for YtMusicSource {
    fn id(&self) -> &SourceId {
        &self.id
    }
    fn display_name(&self) -> &str {
        "YouTube Music"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: true,
            albums: true,
            artists: true,
            playlists: true,
            radio: true,
            lyrics: true,
            downloadable: true,
            requires_network: true,
        }
    }

    async fn track(&self, id: &TrackId) -> Result<Track> {
        let (q, v) = (self.q(), video(id)?.to_owned());
        let d = guard(async move { q.music_details(v).await }).await?;
        Ok(track(&d.track))
    }

    /// Charts (top and trending songs, top artists) and new releases. Either
    /// half can fail on its own; only both failing is an error.
    async fn home(&self) -> Result<Vec<Shelf>> {
        let (q1, q2) = (self.q(), self.q());
        let (charts, new) = tokio::join!(
            guard(async move { q1.music_charts(None).await }),
            guard(async move { q2.music_new_albums().await }),
        );
        let mut shelves = Vec::new();
        let mut first_err = None;
        match charts {
            Ok(c) => {
                let tracks = |v: &[TrackItem]| -> Vec<SearchItem> {
                    v.iter().map(|t| SearchItem::Track(track(t))).collect()
                };
                shelves.push(shelf("top-songs", "Top songs", tracks(&c.top_tracks)));
                shelves.push(shelf("trending", "Trending", tracks(&c.trending_tracks)));
                shelves.push(shelf(
                    "top-artists",
                    "Top artists",
                    c.artists
                        .iter()
                        .map(|a| SearchItem::Artist(artist(a)))
                        .collect(),
                ));
                shelves.push(shelf(
                    "chart-playlists",
                    "Charts",
                    c.playlists
                        .iter()
                        .map(|p| SearchItem::Playlist(playlist(p)))
                        .collect(),
                ));
            }
            Err(e) => first_err = Some(e),
        }
        match new {
            Ok(albums) => shelves.push(shelf(
                "new-releases",
                "New releases",
                albums.iter().map(|a| SearchItem::Album(album(a))).collect(),
            )),
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
        shelves.retain(|s| !s.items.is_empty());
        match (shelves.is_empty(), first_err) {
            (true, Some(e)) => Err(e),
            _ => Ok(shelves),
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Page<SearchItem>> {
        if let Some(c) = &query.continuation {
            let c = Cont::decode(c)?;
            return Ok(match query.kind {
                SearchKind::Tracks => page(self.cont::<TrackItem>(&c).await?, |t| {
                    SearchItem::Track(track(t))
                }),
                SearchKind::Albums => page(self.cont::<AlbumItem>(&c).await?, |a| {
                    SearchItem::Album(album(a))
                }),
                SearchKind::Artists => page(self.cont::<ArtistItem>(&c).await?, |a| {
                    SearchItem::Artist(artist(a))
                }),
                SearchKind::Playlists | SearchKind::ListenerPlaylists => {
                    page(self.cont::<MusicPlaylistItem>(&c).await?, |p| {
                        SearchItem::Playlist(playlist(p))
                    })
                }
            });
        }
        let (q, text) = (self.q(), query.text.clone());
        Ok(match query.kind {
            SearchKind::Tracks => page(
                guard(async move { q.music_search_tracks(text).await })
                    .await?
                    .items,
                |t| SearchItem::Track(track(t)),
            ),
            SearchKind::Albums => page(
                guard(async move { q.music_search_albums(text).await })
                    .await?
                    .items,
                |a| SearchItem::Album(album(a)),
            ),
            SearchKind::Artists => page(
                guard(async move { q.music_search_artists(text).await })
                    .await?
                    .items,
                |a| SearchItem::Artist(artist(a)),
            ),
            kind @ (SearchKind::Playlists | SearchKind::ListenerPlaylists) => page(
                guard(async move {
                    let by_listeners = kind == SearchKind::ListenerPlaylists;
                    q.music_search_playlists(text, by_listeners).await
                })
                .await?
                .items,
                |p| SearchItem::Playlist(playlist(p)),
            ),
        })
    }

    async fn album(&self, id: &AlbumId) -> Result<AlbumDetails> {
        let (q, l) = (self.q(), id.local().to_owned());
        let a = guard(async move { q.music_album(l).await }).await?;
        let mut tracks: Vec<Track> = a.tracks.iter().map(track).collect();
        // Album tracks often come without the album and cover: fill them in.
        for t in &mut tracks {
            t.album.get_or_insert(AlbumRef {
                id: Some(id.clone()),
                title: a.name.clone(),
            });
            if t.artwork.is_empty() {
                t.artwork = artwork(&a.cover);
            }
        }
        Ok(AlbumDetails {
            album: Album {
                id: id.clone(),
                title: a.name.clone(),
                artists: artists(&a.artists),
                year: a.year,
                track_count: Some(u32::from(a.track_count)),
                artwork: artwork(&a.cover),
            },
            tracks: Page::last(tracks),
        })
    }

    async fn artist(&self, id: &ArtistId) -> Result<ArtistDetails> {
        let (q, l) = (self.q(), id.local().to_owned());
        let a = guard(async move { q.music_artist(l, true).await }).await?;
        Ok(ArtistDetails {
            artist: Artist {
                id: id.clone(),
                name: a.name.clone(),
                artwork: artwork(&a.header_image),
            },
            top_tracks: a.tracks.iter().map(track).collect(),
            albums: Page::last(a.albums.iter().map(album).collect()),
            similar: a.similar_artists.iter().map(artist).collect(),
        })
    }

    async fn playlist(&self, id: &PlaylistId) -> Result<Playlist> {
        let (q, l) = (self.q(), id.local().to_owned());
        let p = guard(async move { q.music_playlist(l).await }).await?;
        Ok(Playlist {
            id: id.clone(),
            title: p.name.clone(),
            owner: p.channel.as_ref().map(|c| c.name.clone()),
            description: p.description.as_ref().map(|d| d.to_plaintext()),
            track_count: p.track_count.and_then(|n| u32::try_from(n).ok()),
            artwork: artwork(&p.thumbnail),
            revision: None,
        })
    }

    async fn playlist_tracks(
        &self,
        id: &PlaylistId,
        next: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        if let Some(c) = next {
            return Ok(page(
                self.cont::<TrackItem>(&Cont::decode(c)?).await?,
                track,
            ));
        }
        let (q, l) = (self.q(), id.local().to_owned());
        let p = guard(async move { q.music_playlist(l).await }).await?;
        Ok(page(p.tracks, track))
    }

    async fn radio(&self, seed: &TrackId, next: Option<&Continuation>) -> Result<Page<Track>> {
        let p = match next {
            Some(c) => self.cont::<TrackItem>(&Cont::decode(c)?).await?,
            None => {
                let (q, v) = (self.q(), video(seed)?.to_owned());
                guard(async move { q.music_radio_track(v).await }).await?
            }
        };
        Ok(page(p, track))
    }

    async fn lyrics(&self, id: &TrackId) -> Result<Option<Lyrics>> {
        let (q, v) = (self.q(), video(id)?.to_owned());
        let d = guard(async move { q.music_details(v).await }).await?;
        let Some(lid) = d.lyrics_id else {
            return Ok(None);
        };
        let q = self.q();
        match guard(async move { q.music_lyrics(lid).await }).await {
            Ok(l) => Ok(Some(Lyrics {
                body: LyricsBody::Plain(l.body),
                attribution: Some(l.footer).filter(|f| !f.is_empty()),
                provider: self.id.clone(),
            })),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Runs a rustypipe call on its own task. rustypipe 0.11.4 panics instead of
/// failing when it can't fetch visitor data (offline, blocked network), so a
/// panic becomes a network error here rather than taking down the caller.
fn shelf(id: &str, title: &str, items: Vec<SearchItem>) -> Shelf {
    Shelf {
        id: format!("{SOURCE_ID}:{id}"),
        title: title.into(),
        items,
    }
}

async fn guard<T, F>(fut: F) -> Result<T>
where
    T: Send + 'static,
    F: std::future::Future<Output = std::result::Result<T, RpError>> + Send + 'static,
{
    match tokio::spawn(fut).await {
        Ok(r) => r.map_err(map_err),
        Err(e) if e.is_panic() => Err(Error::Network {
            message: "YouTube Music couldn't be reached".into(),
        }),
        Err(e) => Err(Error::internal(e.to_string())),
    }
}

impl YtMusicSource {
    async fn cont<T>(&self, c: &Cont) -> Result<Paginator<T>>
    where
        T: rustypipe::model::traits::FromYtItem + Send + 'static,
    {
        let (q, c) = (self.q(), c.clone());
        guard(async move {
            q.continuation(&c.token, c.endpoint.into(), c.visitor.as_deref())
                .await
        })
        .await
    }
}

// ---- continuation tokens --------------------------------------------------------

/// What the engine stores as an opaque [`Continuation`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Cont {
    #[serde(rename = "e")]
    endpoint: Endpoint,
    #[serde(rename = "t")]
    token: String,
    #[serde(rename = "v", skip_serializing_if = "Option::is_none")]
    visitor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Endpoint {
    Browse,
    Search,
    Next,
    MusicBrowse,
    MusicSearch,
    MusicNext,
}

impl From<Endpoint> for ContinuationEndpoint {
    fn from(e: Endpoint) -> Self {
        match e {
            Endpoint::Browse => Self::Browse,
            Endpoint::Search => Self::Search,
            Endpoint::Next => Self::Next,
            Endpoint::MusicBrowse => Self::MusicBrowse,
            Endpoint::MusicSearch => Self::MusicSearch,
            Endpoint::MusicNext => Self::MusicNext,
        }
    }
}

impl Endpoint {
    fn of(e: ContinuationEndpoint) -> Self {
        match e {
            ContinuationEndpoint::Browse => Self::Browse,
            ContinuationEndpoint::Search => Self::Search,
            ContinuationEndpoint::Next => Self::Next,
            ContinuationEndpoint::MusicBrowse => Self::MusicBrowse,
            ContinuationEndpoint::MusicSearch => Self::MusicSearch,
            ContinuationEndpoint::MusicNext => Self::MusicNext,
            // A new endpoint in a later rustypipe: music browse is the safe guess.
            _ => Self::MusicBrowse,
        }
    }
}

impl Cont {
    fn decode(c: &Continuation) -> Result<Self> {
        serde_json::from_str(&c.0).map_err(|_| Error::invalid("not a YouTube Music page token"))
    }
    fn encode(&self) -> Continuation {
        Continuation(serde_json::to_string(self).unwrap_or_default())
    }
}

fn page<T, U>(p: Paginator<T>, f: impl Fn(&T) -> U) -> Page<U> {
    let next = p.ctoken.as_ref().map(|t| {
        Cont {
            endpoint: Endpoint::of(p.endpoint),
            token: t.clone(),
            visitor: p.visitor_data.clone(),
        }
        .encode()
    });
    Page {
        items: p.items.iter().map(f).collect(),
        next,
    }
}

// ---- mapping --------------------------------------------------------------------

fn video(id: &TrackId) -> Result<&str> {
    let v = id.local();
    let ok = v.len() == 11
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(v)
    } else {
        Err(Error::invalid(format!("not a YouTube video id: {v}")))
    }
}

fn artwork(t: &[Thumbnail]) -> Vec<Artwork> {
    t.iter()
        .map(|t| Artwork {
            url: t.url.clone(),
            width: Some(t.width),
            height: Some(t.height),
        })
        .collect()
}

fn artists(a: &[rustypipe::model::ArtistId]) -> Vec<ArtistRef> {
    a.iter()
        .map(|a| ArtistRef {
            id: a
                .id
                .as_ref()
                .and_then(|i| ArtistId::new(source_id(), i.clone()).ok()),
            name: a.name.clone(),
        })
        .collect()
}

fn track(t: &TrackItem) -> Track {
    Track {
        id: TrackId::new(source_id(), t.id.clone())
            .unwrap_or_else(|_| unreachable!("video ids are valid local ids")),
        title: t.name.clone(),
        artists: artists(&t.artists),
        album: t.album.as_ref().map(|a| AlbumRef {
            id: AlbumId::new(source_id(), a.id.clone()).ok(),
            title: a.name.clone(),
        }),
        duration_ms: t.duration.map(|s| u64::from(s) * 1000),
        track_number: t.track_nr.map(u32::from),
        disc_number: None,
        year: None,
        isrc: None,
        artwork: artwork(&t.cover),
        bpm: None,
        loudness_db: None,
        // YouTube Music marks explicit tracks only in the UI; not exposed here.
        explicit: false,
    }
}

fn album(a: &AlbumItem) -> Album {
    Album {
        id: AlbumId::new(source_id(), a.id.clone())
            .unwrap_or_else(|_| unreachable!("browse ids are valid local ids")),
        title: a.name.clone(),
        artists: artists(&a.artists),
        year: a.year,
        track_count: None,
        artwork: artwork(&a.cover),
    }
}

fn artist(a: &ArtistItem) -> Artist {
    Artist {
        id: ArtistId::new(source_id(), a.id.clone())
            .unwrap_or_else(|_| unreachable!("channel ids are valid local ids")),
        name: a.name.clone(),
        artwork: artwork(&a.avatar),
    }
}

fn playlist(p: &MusicPlaylistItem) -> Playlist {
    Playlist {
        id: PlaylistId::new(source_id(), p.id.clone())
            .unwrap_or_else(|_| unreachable!("playlist ids are valid local ids")),
        title: p.name.clone(),
        owner: p.channel.as_ref().map(|c| c.name.clone()),
        description: None,
        track_count: p.track_count.and_then(|n| u32::try_from(n).ok()),
        artwork: artwork(&p.thumbnail),
        revision: None,
    }
}

/// Whether a search result is a music video rather than an audio track. The UI
/// groups videos under "versions" (contract: `VersionKind::Video`).
pub fn is_video(t: &TrackItem) -> bool {
    t.track_type == TrackType::Video
}

fn map_err(e: RpError) -> Error {
    match e {
        RpError::HttpStatus(429, _) => Error::RateLimited {
            retry_after_ms: None,
        },
        RpError::HttpStatus(403, _) => Error::BlockedByProvider {
            retry_after_ms: None,
        },
        RpError::HttpStatus(code, msg) => Error::Network {
            message: format!("HTTP {code}: {msg}"),
        },
        RpError::Http(msg) => Error::Network {
            message: msg.into_owned(),
        },
        RpError::Auth(e) => Error::Internal {
            message: e.to_string(),
        },
        RpError::Other(msg) => Error::Internal {
            message: msg.into_owned(),
        },
        RpError::Extraction(e) => match e {
            ExtractionError::NotFound { id, .. } => Error::NotFound { what: id },
            ExtractionError::Unavailable { reason, .. } => match reason {
                UnavailabilityReason::IpBan => Error::BlockedByProvider {
                    retry_after_ms: None,
                },
                UnavailabilityReason::AgeRestricted => Error::Unavailable {
                    reason: UnavailableReason::AgeRestricted,
                },
                UnavailabilityReason::Geoblocked => Error::Unavailable {
                    reason: UnavailableReason::Region,
                },
                UnavailabilityReason::Private => Error::Unavailable {
                    reason: UnavailableReason::Private,
                },
                UnavailabilityReason::Deleted => Error::Unavailable {
                    reason: UnavailableReason::Removed,
                },
                UnavailabilityReason::Premium | UnavailabilityReason::Paid => Error::Unavailable {
                    reason: UnavailableReason::PremiumOnly,
                },
                _ => Error::Unavailable {
                    reason: UnavailableReason::Other,
                },
            },
            ExtractionError::BadRequest(m) => Error::Invalid {
                message: m.into_owned(),
            },
            other => Error::ExtractorOutdated {
                extractor: format!("rustypipe/{}", RUSTYPIPE_VERSION),
                message: other.to_string(),
            },
        },
    }
}

const RUSTYPIPE_VERSION: &str = "0.11.4";

#[cfg(test)]
mod tests;
