//! Song info found in the background (lyrics first). Each song is looked up once and
//! remembered in the library; a miss is retried after [`RETRY_MISS_MS`]. With the off
//! switch set, nothing is looked up and only what is already stored is shown.

use std::sync::OnceLock;

use music_core::Track;
use music_engine::Engine;
use music_enricher::{Enricher, Lyrics, SongQuery};

use super::commands::{on_engine, track_id};
use super::dto::BridgeError;
use super::engine::engine;

/// Library setting: may the app look songs up online? On unless turned off.
const ONLINE_KEY: &str = "info.online";
const LYRICS: &str = "lyrics";
/// A song with no lyrics found is asked about again after 30 days.
const RETRY_MISS_MS: i64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone)]
pub struct LyricLineDto {
    pub start_ms: u32,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LyricsDto {
    /// Words without timing, when known.
    pub plain: Option<String>,
    /// Timed lines; empty when only plain words are known.
    pub lines: Vec<LyricLineDto>,
    /// Where the words came from, for the credit line. Empty when nothing was found.
    pub source_label: String,
    /// The service says the song has no words.
    pub instrumental: bool,
}

impl LyricsDto {
    fn none() -> Self {
        Self {
            plain: None,
            lines: Vec::new(),
            source_label: String::new(),
            instrumental: false,
        }
    }

    fn from_found(l: Lyrics) -> Self {
        let label = "LRCLIB".to_owned();
        match l {
            Lyrics::Synced { lines, plain } => Self {
                plain,
                lines: lines
                    .into_iter()
                    .map(|x| LyricLineDto {
                        start_ms: u32::try_from(x.start_ms).unwrap_or(u32::MAX),
                        text: x.text,
                    })
                    .collect(),
                source_label: label,
                instrumental: false,
            },
            Lyrics::Plain { text } => Self {
                plain: Some(text),
                source_label: label,
                ..Self::none()
            },
            Lyrics::Instrumental => Self {
                source_label: label,
                instrumental: true,
                ..Self::none()
            },
        }
    }
}

fn enricher() -> music_core::Result<&'static Enricher> {
    static E: OnceLock<Enricher> = OnceLock::new();
    if let Some(e) = E.get() {
        return Ok(e);
    }
    let e = Enricher::new().map_err(|e| music_core::Error::Internal {
        message: e.to_string(),
    })?;
    Ok(E.get_or_init(|| e))
}

/// Whether the app may look songs up online.
#[flutter_rust_bridge::frb(sync)]
pub fn online_info_enabled() -> Result<bool, BridgeError> {
    Ok(engine()?
        .library()
        .setting::<bool>(ONLINE_KEY)?
        .unwrap_or(true))
}

/// Turns online lookups on or off. Off stops new lookups; what is stored stays.
#[flutter_rust_bridge::frb(sync)]
pub fn set_online_info_enabled(on: bool) -> Result<(), BridgeError> {
    Ok(engine()?.library().set_setting(ONLINE_KEY, &on)?)
}

/// A song's lyrics: stored ones at once, otherwise looked up (if allowed) and stored.
/// Nothing found is not an error: it returns empty lyrics.
pub async fn lyrics(track_id: String) -> Result<LyricsDto, BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move { lyrics_for(&e, &id.to_string(), || e.track(&id)).await }).await
}

async fn lyrics_for<F, Fut>(e: &Engine, key: &str, track: F) -> music_core::Result<LyricsDto>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = music_core::Result<Track>>,
{
    let lib = e.library();
    let stored = lib.enrichment::<Lyrics>(LYRICS, key)?;
    let fresh_miss = |at: i64| now_ms() - at < RETRY_MISS_MS;
    match stored {
        Some((Some(l), _)) => return Ok(LyricsDto::from_found(l)),
        Some((None, at)) if fresh_miss(at) => return Ok(LyricsDto::none()),
        _ => {}
    }
    if !lib.setting::<bool>(ONLINE_KEY)?.unwrap_or(true) {
        return Ok(LyricsDto::none());
    }
    let t = track().await?;
    let Some(q) = query(&t) else {
        return Ok(LyricsDto::none());
    };
    let found = enricher()?
        .lyrics(&q)
        .await
        .map_err(|e| music_core::Error::Network {
            message: e.to_string(),
        })?;
    lib.set_enrichment(LYRICS, key, found.as_ref())?;
    Ok(found.map_or_else(LyricsDto::none, LyricsDto::from_found))
}

/// Only what identifies the song: title, first artist, album, length.
fn query(t: &Track) -> Option<SongQuery> {
    let artist = t.artists.first()?.name.trim().to_owned();
    Some(SongQuery {
        title: t.title.trim().to_owned(),
        artist,
        album: t.album.as_ref().map(|a| a.title.clone()),
        duration_ms: t.duration_ms,
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{AlbumRef, ArtistRef};

    fn track(artists: &[&str]) -> Track {
        let mut t: Track = serde_json::from_value(serde_json::json!({
            "id": "ytmusic:abc", "title": " Malare ", "artists": [], "album": null,
            "duration_ms": 301000, "track_number": null, "disc_number": null, "year": null,
            "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
        }))
        .expect("track json");
        t.artists = artists
            .iter()
            .map(|n| ArtistRef {
                id: None,
                name: (*n).into(),
            })
            .collect();
        t.album = Some(AlbumRef {
            id: None,
            title: "Premam".into(),
        });
        t
    }

    #[test]
    fn query_sends_only_what_identifies_the_song() {
        let q = query(&track(&["Vijay Yesudas", "Other"])).expect("query");
        assert_eq!(
            q,
            SongQuery {
                title: "Malare".into(),
                artist: "Vijay Yesudas".into(),
                album: Some("Premam".into()),
                duration_ms: Some(301_000),
            }
        );
        assert!(query(&track(&[])).is_none());
    }

    #[test]
    fn found_lyrics_map_to_the_contract_shape() {
        let d = LyricsDto::from_found(Lyrics::Synced {
            lines: music_enricher::parse_lrc("[00:01.00] a\n[00:02.00] b"),
            plain: Some("a\nb".into()),
        });
        assert_eq!(d.lines.len(), 2);
        assert_eq!(d.lines[1].start_ms, 2000);
        assert_eq!(d.source_label, "LRCLIB");
        let i = LyricsDto::from_found(Lyrics::Instrumental);
        assert!(i.instrumental && i.lines.is_empty() && i.plain.is_none());
    }
}
