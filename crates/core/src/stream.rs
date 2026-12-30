use std::path::PathBuf;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::TrackId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCodec {
    Opus,
    Aac,
    Mp3,
    Flac,
    Vorbis,
    Alac,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    Webm,
    /// DASH fragmented MP4 as served by YouTube. Plays in mpv; some players
    /// need a remux before tagging/sharing.
    M4a,
    Ogg,
    Mp3,
    Flac,
    Other,
}

/// What the user prefers; resolvers pick the closest match they have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioPreference {
    /// In order of preference. Empty = resolver's best.
    pub codecs: Vec<AudioCodec>,
    /// Cap for metered connections. `None` = highest available.
    pub max_bitrate_kbps: Option<u32>,
    /// It is for listening now or next, not for saving. Only then may a resolver use
    /// mobile data in place of a network that is refused.
    #[serde(default)]
    pub listening: bool,
    /// The cap to use then: the data saver's, although the device itself is on Wi-Fi.
    #[serde(default)]
    pub mobile_max_kbps: Option<u32>,
}

impl Default for AudioPreference {
    fn default() -> Self {
        Self {
            codecs: vec![AudioCodec::Opus, AudioCodec::Aac],
            max_bitrate_kbps: None,
            listening: false,
            mobile_max_kbps: None,
        }
    }
}

/// How to fetch a remote stream without being throttled.
///
/// Measured Dec 2026: a single plain GET on a YouTube audio URL ran at ~41 KB/s
/// (about 2x a 160 kbps Opus stream), while 1 MiB chunks ran at full speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FetchStrategy {
    /// One request is fine.
    Whole,
    /// `Range: bytes=a-b` headers, `chunk_bytes` at a time.
    RangeHeader { chunk_bytes: u64 },
    /// `&range=a-b` appended to the URL (YouTube's own scheme; returns 200).
    RangeQuery { chunk_bytes: u64 },
    /// Only the resolver that found it can fetch it, with [`StreamResolver::fetch`], for
    /// example over another network than the one in use.
    Resolver { chunk_bytes: u64 },
}

impl FetchStrategy {
    pub const YOUTUBE: Self = Self::RangeHeader {
        chunk_bytes: 1 << 20,
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedStream {
    /// Never persisted: it expires and may embed session data.
    pub url: String,
    /// Extra request headers the URL needs (User-Agent, Referer, ...).
    pub headers: Vec<(String, String)>,
    pub codec: AudioCodec,
    pub container: Container,
    pub bitrate_kbps: Option<u32>,
    pub content_length: Option<u64>,
    pub expires_at_unix_ms: Option<u64>,
    pub fetch: FetchStrategy,
    /// Loudness reported alongside the stream, if any (overrides `Track::loudness_db`).
    pub loudness_db: Option<f32>,
    /// Which extractor produced this, e.g. `ytdlp/2026.12.12`, for bug reports.
    pub resolved_by: String,
}

impl ResolvedStream {
    /// True if the URL is expired or will expire within `margin_ms`.
    /// Pre-resolved "next track" URLs are re-checked with this before loading.
    pub fn is_stale(&self, now_unix_ms: u64, margin_ms: u64) -> bool {
        self.expires_at_unix_ms
            .is_some_and(|exp| now_unix_ms.saturating_add(margin_ms) >= exp)
    }
}

/// What the player is told to open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamLocation {
    /// A local or downloaded file.
    File { path: PathBuf },
    /// A remote URL the player fetches itself. Use only with [`FetchStrategy::Whole`].
    Remote { stream: ResolvedStream },
    /// Served by the engine's local chunking proxy (`http://127.0.0.1:<port>/…`),
    /// which applies the stream's [`FetchStrategy`] for the player.
    Proxied { url: String, stream: ResolvedStream },
}

/// What a resolver should know about the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkHint<'a> {
    /// The device is on another network, of this kind (`Wi-Fi`, `mobile data + VPN`).
    Changed { kind: &'a str },
    /// The listener pressed Retry: ask, even if it was refused a moment ago.
    AskAgain,
}

/// Turns a [`TrackId`] into a playable stream. Separate from [`crate::MusicSource`]
/// so extractors can be swapped, updated or chained without touching catalogues.
///
/// The engine asks every resolver whose [`StreamResolver::handles`] is true, in
/// priority order, and moves on when the error says [`Error::should_fall_back`].
///
/// Planned implementations: `resolver-ytdlp` (desktop: warm yt-dlp worker, `visionos`
/// client first), `resolver-newpipe` (Android: NewPipeExtractor via Kotlin), and the
/// trivial local-file resolver.
#[async_trait]
pub trait StreamResolver: Send + Sync + 'static {
    /// Stable id, e.g. `ytdlp`, `newpipe`, `local`.
    fn id(&self) -> &str;
    /// Lower runs first.
    fn priority(&self) -> i32 {
        0
    }
    fn handles(&self, track: &TrackId) -> bool;

    /// Must be cancel-safe on drop. A spawned helper process must be killed on drop.
    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream>;

    /// Bytes `start..=end` of a stream it found, for [`FetchStrategy::Resolver`].
    /// [`Error::BlockedByProvider`]: the link doesn't work any more, look the song up again.
    async fn fetch(&self, _stream: &ResolvedStream, _start: u64, _end: u64) -> Result<Vec<u8>> {
        Err(Error::unsupported("fetching"))
    }
    fn hint(&self, _hint: NetworkHint<'_>) {}

    /// Start helpers / load caches so the first `resolve` is fast. Called once in
    /// the background at engine start. yt-dlp's first launch took ~24 s in testing.
    async fn warm_up(&self) -> Result<()> {
        Ok(())
    }
    /// Installed extractor version, for the settings screen and bug reports.
    fn version(&self) -> Option<String> {
        None
    }
    /// Fetch a newer extractor if the resolver can (yt-dlp can self-update).
    /// Returns the new version if one was installed.
    async fn update(&self) -> Result<Option<String>> {
        Err(Error::unsupported("update"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staleness() {
        let s = ResolvedStream {
            url: String::new(),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: None,
            expires_at_unix_ms: Some(10_000),
            fetch: FetchStrategy::YOUTUBE,
            loudness_db: None,
            resolved_by: "test".into(),
        };
        assert!(!s.is_stale(5_000, 1_000));
        assert!(s.is_stale(9_500, 1_000));
        assert!(
            !ResolvedStream {
                expires_at_unix_ms: None,
                ..s
            }
            .is_stale(u64::MAX, 0)
        );
    }
}
