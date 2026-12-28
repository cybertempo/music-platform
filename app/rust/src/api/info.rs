//! Song info found in the background (lyrics first). Each song is looked up once and
//! remembered in the library; a miss is retried after [`RETRY_MISS_MS`]. With the off
//! switch set, nothing is looked up and only what is already stored is shown.

use std::sync::OnceLock;

use music_core::{Error, Feature, Track, TrackId};
use music_engine::{CreditTags, Engine, SongInfo};
use music_enricher::{Credits, Enricher, Lyrics, SongQuery};

use super::commands::{on_engine, track_id};
use super::dto::BridgeError;
use super::engine::engine;

/// Library setting: may the app look songs up online? On unless turned off.
const ONLINE_KEY: &str = "info.online";
/// Library setting: does the listener want lyrics? Yes unless turned off.
const LYRICS_KEY: &str = "lyrics.on";
const LYRICS: &str = "lyrics";
const CREDITS: &str = "credits";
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

/// Credits for a song's details page. Empty lists when nothing is known.
#[derive(Debug, Clone, Default)]
pub struct CreditsDto {
    pub singers: Vec<String>,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    /// Everyone else, as "Name (role)".
    pub credits: Vec<String>,
    pub year: Option<u16>,
    pub genre: Option<String>,
    /// ISO 639-3, e.g. `eng`, `mal`.
    pub language: Option<String>,
    /// "MusicBrainz" when anything was found, for the credit line.
    pub source_label: String,
}

impl From<Credits> for CreditsDto {
    fn from(c: Credits) -> Self {
        Self {
            singers: c.singers,
            composers: c.composers,
            lyricists: c.lyricists,
            credits: c.credits,
            year: c.year,
            genre: c.genre,
            language: c.language,
            source_label: "MusicBrainz".to_owned(),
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

/// Whether the listener wants lyrics.
#[flutter_rust_bridge::frb(sync)]
pub fn lyrics_enabled() -> Result<bool, BridgeError> {
    Ok(engine()?
        .library()
        .setting::<bool>(LYRICS_KEY)?
        .unwrap_or(true))
}

/// Shows or hides lyrics. Off also stops looking them up; stored ones are kept.
#[flutter_rust_bridge::frb(sync)]
pub fn set_lyrics_enabled(on: bool) -> Result<(), BridgeError> {
    Ok(engine()?.library().set_setting(LYRICS_KEY, &on)?)
}

/// A song's lyrics: stored ones at once, otherwise looked up (if allowed) and stored.
/// Nothing found is not an error: it returns empty lyrics.
pub async fn lyrics(track_id: String) -> Result<LyricsDto, BridgeError> {
    let id = self::track_id(&track_id)?;
    if !lyrics_enabled()? {
        return Ok(LyricsDto::none());
    }
    on_engine(move |e| async move {
        if !e.has(Feature::Lyrics) {
            return Ok(LyricsDto::none());
        }
        let found = cached(&e, LYRICS, &id, find_lyrics).await?;
        Ok(found.map_or_else(LyricsDto::none, LyricsDto::from_found))
    })
    .await
}

/// Who sang, wrote and produced a song, its year, genre and language (from
/// MusicBrainz). Stored like lyrics; nothing found returns empty credits.
pub async fn song_credits(track_id: String) -> Result<CreditsDto, BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move {
        if !e.has(Feature::SongCredits) {
            return Ok(CreditsDto::default());
        }
        let found = cached(&e, CREDITS, &id, find_credits).await?;
        Ok(found.map(CreditsDto::from).unwrap_or_default())
    })
    .await
}

async fn find_lyrics(t: Track) -> music_core::Result<Option<Lyrics>> {
    let Some(q) = query(&t) else { return Ok(None) };
    enricher()?.lyrics(&q).await.map_err(network)
}

async fn find_credits(t: Track) -> music_core::Result<Option<Credits>> {
    let Some(q) = query(&t) else { return Ok(None) };
    enricher()?
        .credits(&q, t.isrc.as_deref())
        .await
        .map_err(network)
}

/// Gives saved songs their lyrics and credits. Looking them up here also stores them,
/// so the lyrics screen has them with no network.
#[flutter_rust_bridge::frb(ignore)]
pub(crate) struct Lookups;

#[async_trait::async_trait]
impl SongInfo for Lookups {
    async fn lyrics(&self, e: &Engine, t: &Track) -> music_core::Result<Option<String>> {
        let on = e.has(Feature::Lyrics) && e.library().setting(LYRICS_KEY)?.unwrap_or(true);
        may_look_up::<Lyrics>(e, LYRICS, &t.id, on)?;
        let found = cached(e, LYRICS, &t.id, find_lyrics).await?;
        Ok(found.and_then(lyrics_text))
    }

    async fn credits(&self, e: &Engine, t: &Track) -> music_core::Result<Option<CreditTags>> {
        may_look_up::<Credits>(e, CREDITS, &t.id, e.has(Feature::SongCredits))?;
        let found = cached(e, CREDITS, &t.id, find_credits).await?;
        Ok(found.map(|c| CreditTags {
            singers: c.singers,
            composers: c.composers,
            lyricists: c.lyricists,
            others: c.credits,
            year: c.year,
            genre: c.genre,
        }))
    }
}

/// An error when the answer isn't stored and the listener turned lookups off, so the
/// song is asked about again once they are back on.
fn may_look_up<T: serde::de::DeserializeOwned>(
    e: &Engine,
    kind: &str,
    id: &TrackId,
    on: bool,
) -> music_core::Result<()> {
    let lib = e.library();
    let stored = matches!(
        lib.enrichment::<T>(kind, &id.to_string())?,
        Some((Some(_), _))
    );
    if stored || (on && lib.setting::<bool>(ONLINE_KEY)?.unwrap_or(true)) {
        return Ok(());
    }
    Err(Error::unsupported("looking songs up"))
}

/// Timed lyrics as LRC, which most players show in time; otherwise the plain words.
fn lyrics_text(l: Lyrics) -> Option<String> {
    match l {
        Lyrics::Synced { lines, .. } => Some(
            lines
                .iter()
                .map(|l| {
                    let ms = l.start_ms;
                    let (m, s, c) = (ms / 60_000, ms / 1000 % 60, ms % 1000 / 10);
                    format!("[{m:02}:{s:02}.{c:02}] {}", l.text)
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        Lyrics::Plain { text } => Some(text),
        Lyrics::Instrumental => None,
    }
}

fn network(e: music_enricher::Error) -> music_core::Error {
    music_core::Error::Network {
        message: e.to_string(),
    }
}

/// The stored result if there is one (a miss counts for [`RETRY_MISS_MS`]);
/// otherwise, if online lookups are allowed, `fetch` runs and its result is
/// stored. Errors are never stored, so the next read tries again.
async fn cached<T, F, Fut>(
    e: &Engine,
    kind: &str,
    id: &TrackId,
    fetch: F,
) -> music_core::Result<Option<T>>
where
    T: serde::Serialize + serde::de::DeserializeOwned,
    F: FnOnce(Track) -> Fut,
    Fut: std::future::Future<Output = music_core::Result<Option<T>>>,
{
    let lib = e.library();
    let key = id.to_string();
    match lib.enrichment::<T>(kind, &key)? {
        Some((Some(v), _)) => return Ok(Some(v)),
        Some((None, at)) if now_ms() - at < RETRY_MISS_MS => return Ok(None),
        _ => {}
    }
    if !lib.setting::<bool>(ONLINE_KEY)?.unwrap_or(true) {
        return Ok(None);
    }
    let found = fetch(e.track(id).await?).await?;
    lib.set_enrichment(kind, &key, found.as_ref())?;
    Ok(found)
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
    fn credits_carry_their_source_and_empty_means_unknown() {
        let d = CreditsDto::from(Credits {
            recording_id: "r".into(),
            singers: vec!["Ed Sheeran".into()],
            year: Some(2017),
            ..Credits::default()
        });
        assert_eq!(d.singers, ["Ed Sheeran"]);
        assert_eq!(d.year, Some(2017));
        assert_eq!(d.source_label, "MusicBrainz");
        assert!(CreditsDto::default().source_label.is_empty());
    }

    #[test]
    fn saved_lyrics_keep_their_times() {
        let lrc = "[01:02.03] a\n[61:00.50] b";
        let lines = music_enricher::parse_lrc(lrc);
        assert_eq!(lines.len(), 2);
        let text = lyrics_text(Lyrics::Synced { lines, plain: None });
        assert_eq!(text.as_deref(), Some(lrc));
        assert_eq!(lyrics_text(Lyrics::Instrumental), None);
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
