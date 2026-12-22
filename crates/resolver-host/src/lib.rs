//! # resolver-host
//!
//! A [`StreamResolver`] whose work is done by the host app, outside Rust. On Android
//! that is NewPipeExtractor (Java), reached through the Flutter bridge: the phone
//! test on an Android phone found a song in about 2 s and fetched 1 MiB Range chunks
//! unthrottled.
//!
//! The registry is built once at engine start, before the host may have attached
//! its bridge, so the bridge lives in a [`HostSlot`] the app fills later. Until it
//! does, the resolver reports `Unsupported` and the engine moves on to the next one.
//!
//! Stream URLs come back from the host and stay inside the engine, like any other
//! resolver's: they are never logged.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use music_core::{
    AudioPreference, Error, ResolvedStream, Result, SourceId, StreamResolver, TrackId,
};

/// What the host app implements.
#[async_trait]
pub trait HostBridge: Send + Sync + 'static {
    /// Resolves `track` (its source and local ID are in the [`TrackId`]).
    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream>;
    /// Extractor name and version, for the settings screen and bug reports.
    fn version(&self) -> Option<String> {
        None
    }
}

/// Where the app attaches its bridge after the engine has started. Cheap to clone.
#[derive(Clone, Default)]
pub struct HostSlot(Arc<RwLock<Option<Arc<dyn HostBridge>>>>);

impl HostSlot {
    pub fn new() -> Self {
        Self::default()
    }
    /// Attaches (or replaces, after a Dart hot restart) the bridge.
    pub fn attach(&self, bridge: Arc<dyn HostBridge>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(bridge);
    }
    pub fn detach(&self) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = None;
    }
    fn get(&self) -> Option<Arc<dyn HostBridge>> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub struct HostResolver {
    id: String,
    priority: i32,
    sources: Vec<SourceId>,
    slot: HostSlot,
    timeout: Duration,
}

impl HostResolver {
    /// `sources` are the catalogues whose track IDs the host can resolve (for
    /// NewPipe: `ytmusic`, `youtube`). A resolve that takes longer than `timeout`
    /// fails as a network error, so playback never waits forever on the host.
    pub fn new(
        id: impl Into<String>,
        priority: i32,
        sources: Vec<SourceId>,
        slot: HostSlot,
        timeout: Duration,
    ) -> Self {
        Self {
            id: id.into(),
            priority,
            sources,
            slot,
            timeout,
        }
    }
}

#[async_trait]
impl StreamResolver for HostResolver {
    fn id(&self) -> &str {
        &self.id
    }
    fn priority(&self) -> i32 {
        self.priority
    }
    fn handles(&self, track: &TrackId) -> bool {
        self.sources.contains(track.source())
    }

    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let bridge = self
            .slot
            .get()
            .ok_or_else(|| Error::unsupported(format!("{} is not attached yet", self.id)))?;
        let stream = tokio::time::timeout(self.timeout, bridge.resolve(track, pref))
            .await
            .map_err(|_| Error::Network {
                message: format!("{} took longer than {:?}", self.id, self.timeout),
            })??;
        validate(&stream)?;
        Ok(stream)
    }

    fn version(&self) -> Option<String> {
        self.slot.get().and_then(|b| b.version())
    }
}

/// Rejects replies the engine can't use safely: only HTTPS, and a known length for
/// chunked fetching (the cache needs it).
fn validate(s: &ResolvedStream) -> Result<()> {
    if !s.url.starts_with("https://") {
        return Err(Error::internal("host returned a non-HTTPS stream"));
    }
    if s.fetch != music_core::FetchStrategy::Whole && s.content_length.is_none() {
        return Err(Error::internal(
            "host returned a chunked stream without its length",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{AudioCodec, Container, FetchStrategy};

    struct Fake(Result<ResolvedStream>, Duration);

    #[async_trait]
    impl HostBridge for Fake {
        async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
            tokio::time::sleep(self.1).await;
            self.0.clone()
        }
        fn version(&self) -> Option<String> {
            Some("NewPipeExtractor 0.27.1".into())
        }
    }

    fn stream(url: &str, len: Option<u64>) -> ResolvedStream {
        ResolvedStream {
            url: url.into(),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: len,
            expires_at_unix_ms: None,
            fetch: FetchStrategy::YOUTUBE,
            loudness_db: None,
            resolved_by: "newpipe/0.27.1".into(),
        }
    }

    fn resolver(slot: &HostSlot) -> HostResolver {
        HostResolver::new(
            "newpipe",
            0,
            vec![SourceId::new("ytmusic").unwrap()],
            slot.clone(),
            Duration::from_millis(200),
        )
    }

    fn yt() -> TrackId {
        "ytmusic:Jb6gcoR266U".parse().unwrap()
    }

    #[tokio::test]
    async fn unattached_falls_back() {
        let slot = HostSlot::new();
        let r = resolver(&slot);
        assert!(r.handles(&yt()));
        assert!(!r.handles(&"local:x".parse().unwrap()));
        let e = r
            .resolve(&yt(), &AudioPreference::default())
            .await
            .unwrap_err();
        assert!(e.should_fall_back(), "{e:?}");
        assert_eq!(r.version(), None);
    }

    #[tokio::test]
    async fn attached_bridge_resolves() {
        let slot = HostSlot::new();
        let r = resolver(&slot);
        slot.attach(Arc::new(Fake(
            Ok(stream("https://example.invalid/a", Some(3_000_000))),
            Duration::ZERO,
        )));
        let s = r.resolve(&yt(), &AudioPreference::default()).await.unwrap();
        assert_eq!(s.content_length, Some(3_000_000));
        assert_eq!(r.version().as_deref(), Some("NewPipeExtractor 0.27.1"));
        slot.detach();
        assert!(r.resolve(&yt(), &AudioPreference::default()).await.is_err());
    }

    #[tokio::test]
    async fn host_errors_pass_through() {
        let slot = HostSlot::new();
        let r = resolver(&slot);
        slot.attach(Arc::new(Fake(
            Err(Error::BlockedByProvider {
                retry_after_ms: None,
            }),
            Duration::ZERO,
        )));
        let e = r
            .resolve(&yt(), &AudioPreference::default())
            .await
            .unwrap_err();
        assert!(matches!(e, Error::BlockedByProvider { .. }));
    }

    #[tokio::test]
    async fn slow_host_times_out() {
        let slot = HostSlot::new();
        let r = resolver(&slot);
        slot.attach(Arc::new(Fake(
            Ok(stream("https://example.invalid/a", Some(1))),
            Duration::from_secs(5),
        )));
        let e = r
            .resolve(&yt(), &AudioPreference::default())
            .await
            .unwrap_err();
        assert!(matches!(e, Error::Network { .. }), "{e:?}");
    }

    #[tokio::test]
    async fn unsafe_replies_are_rejected() {
        let slot = HostSlot::new();
        let r = resolver(&slot);
        slot.attach(Arc::new(Fake(
            Ok(stream("http://plain.invalid/a", Some(1))),
            Duration::ZERO,
        )));
        assert!(r.resolve(&yt(), &AudioPreference::default()).await.is_err());
        slot.attach(Arc::new(Fake(
            Ok(stream("https://example.invalid/a", None)),
            Duration::ZERO,
        )));
        assert!(r.resolve(&yt(), &AudioPreference::default()).await.is_err());
    }
}
