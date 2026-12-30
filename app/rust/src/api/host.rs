//! Lets the Flutter app resolve streams for the engine (NewPipeExtractor on
//! Android). Dart registers one callback with [`set_host_resolver`]; the engine's
//! `newpipe` resolver calls it. Until then that resolver reports `Unsupported`
//! and the engine tries the next one.

use std::future::Future;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::Duration;

use flutter_rust_bridge::DartFnFuture;
use music_core::{
    AudioCodec, AudioPreference, Container, Error, FetchStrategy, ResolvedStream, Result, SourceId,
    TrackId, UnavailableReason,
};
use resolver_guard::MobileData;
use resolver_host::{HostBridge, HostResolver, HostSlot};

/// Filled by `set_host_resolver`, read at resolve time.
static SLOT: LazyLock<HostSlot> = LazyLock::new(HostSlot::new);

/// NewPipe's cold lookup took 2.9 s on the phone test; allow for a slow network.
const HOST_TIMEOUT: Duration = Duration::from_secs(20);

/// Catalogues whose IDs are YouTube video IDs (same list as resolver-ytdlp).
const YOUTUBE_SOURCES: [&str; 2] = ["ytmusic", "youtube"];

pub(crate) fn newpipe_resolver() -> HostResolver {
    let sources = YOUTUBE_SOURCES
        .iter()
        .filter_map(|s| SourceId::new(*s).ok())
        .collect();
    HostResolver::new("newpipe", 10, sources, SLOT.clone(), HOST_TIMEOUT)
}

#[derive(Debug, Clone, Copy)]
pub enum HostCodecDto {
    Opus,
    Aac,
    Mp3,
    Flac,
    Vorbis,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub enum HostContainerDto {
    Webm,
    M4a,
    Ogg,
    Mp3,
    Other,
}

#[derive(Debug, Clone)]
pub struct HostResolveRequestDto {
    /// Catalogue, e.g. `ytmusic`.
    pub source: String,
    /// The catalogue's own ID (a YouTube video ID for `ytmusic`).
    pub local_id: String,
    /// In order of preference.
    pub preferred_codecs: Vec<HostCodecDto>,
    pub max_bitrate_kbps: Option<u32>,
    /// Over the phone's mobile data, although it is on another network.
    pub over_mobile: bool,
}

/// Bytes `start..=end` of a stream that was looked up over mobile data.
#[derive(Debug, Clone)]
pub struct HostFetchRequestDto {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone)]
pub enum HostFetchReplyDto {
    Ok(Vec<u8>),
    Failed {
        failure: HostFailureDto,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct HostStreamDto {
    /// Must be HTTPS. Never log it.
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub codec: HostCodecDto,
    pub container: HostContainerDto,
    pub bitrate_kbps: Option<u32>,
    /// Needed for chunked fetching.
    pub content_length: Option<u64>,
    pub expires_at_unix_ms: Option<u64>,
    /// `Range` header chunk size; `None` fetches in one request.
    pub chunk_bytes: Option<u64>,
    /// e.g. `newpipe/0.27.1`.
    pub resolved_by: String,
}

/// Failure kinds the host can report; each maps to an engine error so fallback
/// and the UI's outage messages work the same as for any other resolver.
#[derive(Debug, Clone, Copy)]
pub enum HostFailureDto {
    Network,
    Offline,
    RateLimited,
    /// "Sign in to confirm you're not a bot".
    BlockedByProvider,
    NotFound,
    AgeRestricted,
    RegionBlocked,
    PrivateOrRemoved,
    PremiumOnly,
    /// The extractor no longer understands YouTube; an app update may fix it.
    ExtractorOutdated,
    /// No playable progressive audio stream.
    NoAudio,
    Other,
}

#[derive(Debug, Clone)]
pub enum HostResolveReplyDto {
    Ok(HostStreamDto),
    Failed {
        failure: HostFailureDto,
        /// Short, URL-free description for logs.
        message: String,
        retry_after_ms: Option<u64>,
    },
}

type Callback =
    Arc<dyn Fn(HostResolveRequestDto) -> DartFnFuture<HostResolveReplyDto> + Send + Sync>;

type FetchCallback =
    Arc<dyn Fn(HostFetchRequestDto) -> DartFnFuture<HostFetchReplyDto> + Send + Sync>;

/// How the app looks songs up and fetches them over mobile data, once it said so.
static MOBILE: RwLock<Option<(Arc<DartBridge>, FetchCallback)>> = RwLock::new(None);

/// Waking mobile data takes a few seconds on top of the lookup.
const MOBILE_TIMEOUT: Duration = Duration::from_secs(30);

/// The phone's mobile data, for `resolver-guard`.
pub(crate) struct HostMobileData;

impl HostMobileData {
    fn host() -> Result<(Arc<DartBridge>, FetchCallback)> {
        let host = MOBILE.read().unwrap_or_else(|e| e.into_inner());
        host.clone()
            .ok_or_else(|| Error::unsupported("mobile data"))
    }
}

async fn in_time<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(MOBILE_TIMEOUT, work)
        .await
        .map_err(|_| Error::Network {
            message: "mobile data took too long".into(),
        })?
}

#[async_trait::async_trait]
impl MobileData for HostMobileData {
    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let (bridge, _) = Self::host()?;
        in_time(bridge.look_up(track, pref, true)).await
    }

    async fn fetch(&self, stream: &ResolvedStream, start: u64, end: u64) -> Result<Vec<u8>> {
        let (_, fetch) = Self::host()?;
        let request = HostFetchRequestDto {
            url: stream.url.clone(),
            headers: stream.headers.clone(),
            start: start as i64,
            end: end as i64,
        };
        in_time(async {
            match fetch(request).await {
                HostFetchReplyDto::Ok(bytes) => Ok(bytes),
                HostFetchReplyDto::Failed { failure, message } => {
                    Err(failure_to_error(failure, message, None, "mobile data"))
                }
            }
        })
        .await
    }
}

struct DartBridge {
    callback: Callback,
    version: String,
}

impl DartBridge {
    async fn look_up(
        &self,
        track: &TrackId,
        pref: &AudioPreference,
        over_mobile: bool,
    ) -> Result<ResolvedStream> {
        let req = HostResolveRequestDto {
            source: track.source().as_str().to_owned(),
            local_id: track.local().to_owned(),
            preferred_codecs: pref.codecs.iter().map(|c| codec_dto(*c)).collect(),
            max_bitrate_kbps: pref.max_bitrate_kbps,
            over_mobile,
        };
        reply_to_stream((self.callback)(req).await, &self.version)
    }
}

#[async_trait::async_trait]
impl HostBridge for DartBridge {
    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        self.look_up(track, pref, false).await
    }
    fn version(&self) -> Option<String> {
        Some(self.version.clone())
    }
}

/// Registers the app's resolver. A later call replaces it (a hot restart, or a
/// newer extractor after an update). `version` is shown in settings and reports.
/// `fetch` downloads what `callback` found over mobile data.
pub fn set_host_resolver(
    version: String,
    callback: impl Fn(HostResolveRequestDto) -> DartFnFuture<HostResolveReplyDto>
    + Send
    + Sync
    + 'static,
    fetch: impl Fn(HostFetchRequestDto) -> DartFnFuture<HostFetchReplyDto> + Send + Sync + 'static,
) {
    let bridge = Arc::new(DartBridge {
        callback: Arc::new(callback),
        version,
    });
    SLOT.attach(bridge.clone());
    *MOBILE.write().unwrap_or_else(|e| e.into_inner()) = Some((bridge, Arc::new(fetch)));
}

/// Unregisters it; YouTube then falls back to other resolvers or saved copies.
#[flutter_rust_bridge::frb(sync)]
pub fn clear_host_resolver() {
    SLOT.detach();
    *MOBILE.write().unwrap_or_else(|e| e.into_inner()) = None;
}

fn codec_dto(c: AudioCodec) -> HostCodecDto {
    match c {
        AudioCodec::Opus => HostCodecDto::Opus,
        AudioCodec::Aac => HostCodecDto::Aac,
        AudioCodec::Mp3 => HostCodecDto::Mp3,
        AudioCodec::Flac => HostCodecDto::Flac,
        AudioCodec::Vorbis => HostCodecDto::Vorbis,
        AudioCodec::Alac | AudioCodec::Other => HostCodecDto::Other,
    }
}

fn reply_to_stream(reply: HostResolveReplyDto, version: &str) -> Result<ResolvedStream> {
    match reply {
        HostResolveReplyDto::Ok(s) => Ok(ResolvedStream {
            url: s.url,
            headers: s.headers,
            codec: match s.codec {
                HostCodecDto::Opus => AudioCodec::Opus,
                HostCodecDto::Aac => AudioCodec::Aac,
                HostCodecDto::Mp3 => AudioCodec::Mp3,
                HostCodecDto::Flac => AudioCodec::Flac,
                HostCodecDto::Vorbis => AudioCodec::Vorbis,
                HostCodecDto::Other => AudioCodec::Other,
            },
            container: match s.container {
                HostContainerDto::Webm => Container::Webm,
                HostContainerDto::M4a => Container::M4a,
                HostContainerDto::Ogg => Container::Ogg,
                HostContainerDto::Mp3 => Container::Mp3,
                HostContainerDto::Other => Container::Other,
            },
            bitrate_kbps: s.bitrate_kbps,
            content_length: s.content_length,
            expires_at_unix_ms: s.expires_at_unix_ms,
            fetch: match s.chunk_bytes {
                Some(chunk_bytes) if chunk_bytes > 0 => FetchStrategy::RangeHeader { chunk_bytes },
                _ => FetchStrategy::Whole,
            },
            loudness_db: None,
            resolved_by: s.resolved_by,
        }),
        HostResolveReplyDto::Failed {
            failure,
            message,
            retry_after_ms,
        } => Err(failure_to_error(failure, message, retry_after_ms, version)),
    }
}

fn failure_to_error(
    failure: HostFailureDto,
    message: String,
    retry_after_ms: Option<u64>,
    version: &str,
) -> Error {
    let unavailable = |reason| Error::Unavailable { reason };
    match failure {
        HostFailureDto::Network => Error::Network { message },
        HostFailureDto::Offline => Error::Offline,
        HostFailureDto::RateLimited => Error::RateLimited { retry_after_ms },
        HostFailureDto::BlockedByProvider => Error::BlockedByProvider { retry_after_ms },
        HostFailureDto::NotFound => Error::NotFound { what: message },
        HostFailureDto::AgeRestricted => unavailable(UnavailableReason::AgeRestricted),
        HostFailureDto::RegionBlocked => unavailable(UnavailableReason::Region),
        HostFailureDto::PrivateOrRemoved => unavailable(UnavailableReason::Removed),
        HostFailureDto::PremiumOnly => unavailable(UnavailableReason::PremiumOnly),
        HostFailureDto::ExtractorOutdated => Error::ExtractorOutdated {
            extractor: version.to_owned(),
            message,
        },
        HostFailureDto::NoAudio => unavailable(UnavailableReason::Other),
        HostFailureDto::Other => Error::Internal { message },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(chunk: Option<u64>) -> HostStreamDto {
        HostStreamDto {
            url: "https://example.invalid/a".into(),
            headers: vec![("User-Agent".into(), "x".into())],
            codec: HostCodecDto::Opus,
            container: HostContainerDto::Webm,
            bitrate_kbps: Some(160),
            content_length: Some(4_000_000),
            expires_at_unix_ms: Some(1),
            chunk_bytes: chunk,
            resolved_by: "newpipe/0.27.1".into(),
        }
    }

    #[test]
    fn ok_reply_maps_fields() {
        let s = reply_to_stream(HostResolveReplyDto::Ok(stream(Some(1 << 20))), "v").unwrap();
        assert_eq!(s.codec, AudioCodec::Opus);
        assert_eq!(s.container, Container::Webm);
        assert_eq!(s.fetch, FetchStrategy::YOUTUBE);
        assert_eq!(s.content_length, Some(4_000_000));
        let s = reply_to_stream(HostResolveReplyDto::Ok(stream(None)), "v").unwrap();
        assert_eq!(s.fetch, FetchStrategy::Whole);
    }

    #[test]
    fn failures_map_to_engine_errors() {
        let fail = |f| HostResolveReplyDto::Failed {
            failure: f,
            message: "m".into(),
            retry_after_ms: Some(5),
        };
        let e = reply_to_stream(fail(HostFailureDto::BlockedByProvider), "np").unwrap_err();
        assert!(matches!(
            e,
            Error::BlockedByProvider {
                retry_after_ms: Some(5)
            }
        ));
        assert!(e.should_fall_back());
        let e = reply_to_stream(fail(HostFailureDto::ExtractorOutdated), "np").unwrap_err();
        assert!(matches!(e, Error::ExtractorOutdated { ref extractor, .. } if extractor == "np"));
        let e = reply_to_stream(fail(HostFailureDto::Network), "np").unwrap_err();
        assert!(e.is_retryable());
        let e = reply_to_stream(fail(HostFailureDto::AgeRestricted), "np").unwrap_err();
        assert!(matches!(
            e,
            Error::Unavailable {
                reason: UnavailableReason::AgeRestricted
            }
        ));
    }

    #[test]
    fn resolver_handles_youtube_ids_only() {
        use music_core::StreamResolver;
        let r = newpipe_resolver();
        assert!(r.handles(&"ytmusic:Jb6gcoR266U".parse().unwrap()));
        assert!(r.handles(&"youtube:Jb6gcoR266U".parse().unwrap()));
        assert!(!r.handles(&"local:abc".parse().unwrap()));
    }
}
