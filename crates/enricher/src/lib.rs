//! Fills in what a song's source doesn't give: lyrics first (from LRCLIB), more
//! kinds later (album and artist details, credits, cover art).
//!
//! Rules every lookup follows:
//! - It sends only what identifies the song (title, artist, album, length). Never
//!   who is listening, what else they played, or any account.
//! - One request at a time per service, with a minimum gap between requests.
//! - An honest User-Agent naming the app and its homepage, as the services ask.
//! - Caching is the caller's job (the library database), so each song is looked up
//!   once, not on every play.

mod lrc;
mod musicbrainz;

use std::time::Duration;

use serde::Deserialize;
use tokio::sync::Mutex;
use tokio::time::Instant;

pub use lrc::{LyricLine, parse_lrc};
pub use musicbrainz::Credits;

/// LRCLIB's public API. Free, no account, no key.
pub const LRCLIB: &str = "https://lrclib.net";

/// MusicBrainz's public API. Free, no key; asks for at most one request a second
/// and a User-Agent naming the app.
pub const MUSICBRAINZ: &str = "https://musicbrainz.org";

/// Names the app and where to find it, as LRCLIB and MusicBrainz ask of clients.
pub const USER_AGENT: &str = concat!(
    "Xendale/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/cybertempo/music-platform)"
);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Offline, timed out, or the service is down. Not cached: try again later.
    #[error("couldn't reach the song info service: {0}")]
    Network(String),
    /// The service answered something we can't read.
    #[error("unexpected reply from the song info service: {0}")]
    Unexpected(String),
}

/// What identifies a song for a lookup. Nothing else is ever sent.
#[derive(Debug, Clone, PartialEq)]
pub struct SongQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Lyrics {
    /// Timed lines, for scrolling lyrics.
    Synced {
        lines: Vec<LyricLine>,
        plain: Option<String>,
    },
    /// Words without timing.
    Plain { text: String },
    /// The service says the song has no words.
    Instrumental,
}

/// Talks to the open services, one request at a time with a gap between them.
pub struct Enricher {
    http: reqwest::Client,
    lrclib: String,
    musicbrainz: String,
    gap: Duration,
    /// One gate per service: each gets its own one-at-a-time, gap-spaced line.
    lrclib_gate: Mutex<Option<Instant>>,
    musicbrainz_gate: Mutex<Option<Instant>>,
}

impl Enricher {
    pub fn new() -> Result<Self, Error> {
        Self::with_base(LRCLIB, Duration::from_secs(1))
    }

    /// For tests: another server address and gap.
    pub fn with_base(lrclib: &str, gap: Duration) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(Self {
            http,
            lrclib: lrclib.trim_end_matches('/').to_owned(),
            musicbrainz: MUSICBRAINZ.to_owned(),
            gap,
            lrclib_gate: Mutex::new(None),
            musicbrainz_gate: Mutex::new(None),
        })
    }

    /// For tests: another MusicBrainz address.
    pub fn with_musicbrainz(mut self, base: &str) -> Self {
        self.musicbrainz = base.trim_end_matches('/').to_owned();
        self
    }

    /// Lyrics for a song, or `None` if no service has them.
    ///
    /// Tries an exact match on title, artist, album and length first, then a search
    /// with the title cleaned of video words ("Official Video", "Lyrics") and accepts
    /// a result only if its length is within 3 seconds.
    pub async fn lyrics(&self, q: &SongQuery) -> Result<Option<Lyrics>, Error> {
        if q.title.trim().is_empty() || q.artist.trim().is_empty() {
            return Ok(None);
        }
        if let Some(r) = self.lrclib_get(q).await? {
            return Ok(r.into_lyrics());
        }
        let title = clean_title(&q.title);
        let found = self.lrclib_search(&title, &q.artist).await?;
        let pick = found
            .into_iter()
            .find(|r| match (q.duration_ms, r.duration) {
                (Some(ms), Some(s)) => (ms as f64 / 1000.0 - s).abs() <= 3.0,
                // Without lengths to compare, only trust a title match.
                _ => r.track_name.eq_ignore_ascii_case(&title),
            });
        Ok(pick.and_then(LrclibRecord::into_lyrics))
    }

    async fn lrclib_get(&self, q: &SongQuery) -> Result<Option<LrclibRecord>, Error> {
        let mut params = vec![
            ("track_name", q.title.clone()),
            ("artist_name", q.artist.clone()),
        ];
        if let Some(a) = q.album.as_ref().filter(|a| !a.is_empty()) {
            params.push(("album_name", a.clone()));
        }
        if let Some(ms) = q.duration_ms {
            params.push(("duration", ((ms + 500) / 1000).to_string()));
        }
        let url = format!("{}/api/get", self.lrclib);
        match self.get_json(&self.lrclib_gate, &url, &params).await? {
            Some(v) => serde_json::from_value(v)
                .map(Some)
                .map_err(|e| Error::Unexpected(e.to_string())),
            None => Ok(None),
        }
    }

    async fn lrclib_search(&self, title: &str, artist: &str) -> Result<Vec<LrclibRecord>, Error> {
        let params = [
            ("track_name", title.to_owned()),
            ("artist_name", artist.to_owned()),
        ];
        let url = format!("{}/api/search", self.lrclib);
        match self.get_json(&self.lrclib_gate, &url, &params).await? {
            Some(v) => serde_json::from_value(v).map_err(|e| Error::Unexpected(e.to_string())),
            None => Ok(Vec::new()),
        }
    }

    /// One polite GET: waits for the gap, then returns the JSON body, or `None` on 404.
    async fn get_json(
        &self,
        gate: &Mutex<Option<Instant>>,
        url: &str,
        params: &[(&str, String)],
    ) -> Result<Option<serde_json::Value>, Error> {
        let mut last = gate.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep_until(t + self.gap).await;
        }
        let res = self.http.get(url).query(params).send().await;
        *last = Some(Instant::now());
        drop(last);
        let res = res.map_err(|e| Error::Network(e.without_url().to_string()))?;
        let status = res.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(Error::Network(format!("HTTP {}", status.as_u16())));
        }
        let body = res
            .bytes()
            .await
            .map_err(|e| Error::Network(e.without_url().to_string()))?;
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|e| Error::Unexpected(e.to_string()))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    #[serde(default)]
    track_name: String,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl LrclibRecord {
    fn into_lyrics(self) -> Option<Lyrics> {
        let plain = self.plain_lyrics.filter(|s| !s.trim().is_empty());
        if let Some(s) = self.synced_lyrics.as_deref() {
            let lines = parse_lrc(s);
            if !lines.is_empty() {
                return Some(Lyrics::Synced { lines, plain });
            }
        }
        if let Some(text) = plain {
            return Some(Lyrics::Plain { text });
        }
        self.instrumental.then_some(Lyrics::Instrumental)
    }
}

/// Drops the video words YouTube titles carry: "Song (Official Video)" → "Song".
/// Keeps brackets that are part of the song's name, like "(Reprise)" or "(feat. X)".
pub fn clean_title(title: &str) -> String {
    const NOISE: &[&str] = &[
        "official",
        "video",
        "lyric",
        "lyrics",
        "audio",
        "visualizer",
        "hd",
        "4k",
        "hq",
        "mv",
        "m/v",
        "remastered",
    ];
    let noisy = |inner: &str| {
        inner.contains("full song")
            || inner
                .split(|c: char| !c.is_alphanumeric() && c != '/')
                .any(|t| NOISE.contains(&t))
    };
    let mut out = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let close_ch = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[open..].find(close_ch) else {
            break;
        };
        let inner = rest[open + 1..open + len].to_lowercase();
        out.push_str(&rest[..open]);
        if !noisy(&inner) {
            out.push_str(&rest[open..open + len + 1]);
        }
        rest = &rest[open + len + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_words_are_dropped_but_song_parts_stay() {
        assert_eq!(clean_title("Malare (Official Video)"), "Malare");
        assert_eq!(
            clean_title("Song [Lyric Video] (feat. X)"),
            "Song (feat. X)"
        );
        assert_eq!(clean_title("Theme (Reprise)"), "Theme (Reprise)");
        assert_eq!(clean_title("Track (4K Remastered)"), "Track");
        assert_eq!(clean_title("Unclosed (thing"), "Unclosed (thing");
    }

    #[test]
    fn user_agent_names_the_app_and_homepage() {
        assert!(USER_AGENT.starts_with("Xendale/"));
        assert!(USER_AGENT.contains("github.com/cybertempo/music-platform"));
    }
}
