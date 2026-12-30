//! Playback and Save through the shared cache and local proxy.
//!
//! A chunked remote stream is never handed to the player directly. The engine opens an
//! [`Asset`] for it and gives the player a proxy handle on 127.0.0.1, so playback and
//! Save share one transfer, a seek fetches its chunk first, an expired link is refreshed
//! once through the resolvers, and stream URLs never leave the engine.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use music_cache::{
    Asset, AssetConfig, AssetIdentity, CacheError, ChunkFetcher, FetchError, HttpFetcher, Proxy,
    RangeMode, Source, http_client,
};
use music_core::{
    AudioCodec, AudioPreference, Container, Error, FetchStrategy, ResolvedStream, Result, TrackId,
    UnavailableReason,
};
use tokio::sync::OnceCell;

use crate::registry::Registry;

/// Handles the proxy keeps open; older ones are revoked (design: "proxy handles").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandleRole {
    Current,
    Next,
    Preview,
}

pub(crate) struct Media {
    dir: PathBuf,
    proxy: OnceCell<Proxy>,
    assets: Mutex<HashMap<String, Weak<Asset>>>,
    /// One open at a time per asset, so playback and a preload of the same track
    /// share one asset instead of racing over its files.
    opening: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    handles: Mutex<HashMap<HandleRole, String>>,
    /// Most bytes the stream cache may hold (audit M9).
    limit: std::sync::atomic::AtomicU64,
    /// Set while a prune runs, so opens don't stack them up.
    pruning: Arc<std::sync::atomic::AtomicBool>,
}

/// Default stream cache limit: 2 GiB, about 200 hours of Opus 160.
pub const DEFAULT_CACHE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets one caller at a time open an asset. It is forgotten once nobody uses it, also when
/// opening fails or is given up.
struct Gate<'a> {
    all: &'a Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    id: &'a str,
    lock: Arc<tokio::sync::Mutex<()>>,
}

impl<'a> Gate<'a> {
    fn new(all: &'a Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>, id: &'a str) -> Self {
        let gate = lock(all).entry(id.to_owned()).or_default().clone();
        Self {
            all,
            id,
            lock: gate,
        }
    }
}

impl Drop for Gate<'_> {
    fn drop(&mut self) {
        let mut all = lock(self.all);
        // The map's own and this one: nobody else waits for it.
        if Arc::strong_count(&self.lock) <= 2 {
            all.remove(self.id);
        }
    }
}

impl Media {
    pub(crate) fn new(cache_dir: PathBuf) -> Self {
        Self {
            dir: cache_dir.join("streams"),
            proxy: OnceCell::new(),
            assets: Mutex::new(HashMap::new()),
            opening: Mutex::new(HashMap::new()),
            handles: Mutex::new(HashMap::new()),
            limit: std::sync::atomic::AtomicU64::new(DEFAULT_CACHE_LIMIT),
            pruning: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub(crate) fn set_limit(&self, bytes: u64) {
        self.limit
            .store(bytes, std::sync::atomic::Ordering::Relaxed);
    }

    /// IDs of assets that are open right now (playing, preloaded or saving).
    fn in_use(&self) -> std::collections::HashSet<String> {
        lock(&self.assets)
            .iter()
            .filter(|(_, w)| w.strong_count() > 0)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Trims the cache to its limit in the background, oldest use first, never
    /// touching an open asset. Runs at most one at a time.
    pub(crate) fn prune_soon(&self) {
        use std::sync::atomic::Ordering;
        if self.pruning.swap(true, Ordering::AcqRel) {
            return;
        }
        let (dir, limit, keep, flag) = (
            self.dir.clone(),
            self.limit.load(Ordering::Relaxed),
            self.in_use(),
            self.pruning.clone(),
        );
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            flag.store(false, Ordering::Release);
            return;
        };
        rt.spawn_blocking(move || {
            match music_cache::prune(&dir, limit, &keep) {
                Ok(r) if r.removed_assets > 0 => tracing::info!(
                    removed = r.removed_assets,
                    freed = r.removed_bytes,
                    kept = r.kept_bytes,
                    "trimmed the stream cache"
                ),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "couldn't trim the stream cache"),
            }
            flag.store(false, Ordering::Release);
        });
    }

    /// Removes every cached stream that isn't open right now.
    pub(crate) async fn clear(&self) -> Result<()> {
        let (dir, keep) = (self.dir.clone(), self.in_use());
        tokio::task::spawn_blocking(move || music_cache::prune(&dir, 0, &keep))
            .await
            .map_err(|e| Error::internal(e.to_string()))?
            .map_err(|e| Error::internal(format!("clearing the cache: {e}")))?;
        Ok(())
    }

    /// Whether this stream should go through the cache.
    pub(crate) fn wants(stream: &ResolvedStream) -> bool {
        stream.content_length.is_some() && stream.fetch != FetchStrategy::Whole
    }

    /// A copy of `track` the cache holds in full, in any format.
    pub(crate) async fn complete_copy(&self, track: &TrackId) -> Option<PathBuf> {
        let (dir, prefix) = (self.dir.clone(), hex(&format!("{track}|")));
        tokio::task::spawn_blocking(move || music_cache::complete_copy(&dir, &prefix))
            .await
            .ok()
            .flatten()
    }

    /// Opens (or reuses) the asset for `track` in this format.
    pub(crate) async fn asset(
        &self,
        registry: Weak<Registry>,
        track: &TrackId,
        pref: &AudioPreference,
        stream: ResolvedStream,
    ) -> Result<Arc<Asset>> {
        let id = asset_id(track, &stream);
        if let Some(a) = lock(&self.assets).get(&id).and_then(Weak::upgrade) {
            return Ok(a);
        }
        let gate = Gate::new(&self.opening, &id);
        let _open = gate.lock.lock().await;
        // Another caller may have opened it while this one waited.
        if let Some(a) = lock(&self.assets).get(&id).and_then(Weak::upgrade) {
            return Ok(a);
        }
        let chunk_bytes = match stream.fetch {
            FetchStrategy::RangeHeader { chunk_bytes }
            | FetchStrategy::RangeQuery { chunk_bytes }
            | FetchStrategy::Resolver { chunk_bytes } => chunk_bytes,
            FetchStrategy::Whole => stream.content_length.unwrap_or(1).max(1),
        };
        let cfg = AssetConfig {
            dir: self.dir.clone(),
            id: id.clone(),
            extension: extension(stream.container).into(),
            chunk_bytes,
            head_bytes: music_cache::HEAD_BYTES,
            mime: mime(stream.container, stream.codec).into(),
        };
        let source = Arc::new(ResolverSource {
            registry,
            track: track.clone(),
            pref: pref.clone(),
            first: Mutex::new(Some(stream)),
        });
        let dir = cfg.dir.clone();
        let asset = Asset::open(cfg, source)
            .await
            .map_err(|e| cache_error(&e))?;
        music_cache::touch(&dir, &id);
        {
            let mut assets = lock(&self.assets);
            assets.retain(|_, w| w.strong_count() > 0);
            assets.insert(id.clone(), Arc::downgrade(&asset));
        }
        self.prune_soon();
        Ok(asset)
    }

    /// Why the last stream broke, if that was within the last minute.
    pub(crate) fn recent_problem(&self) -> Option<Arc<CacheError>> {
        self.proxy
            .get()?
            .recent_problem(std::time::Duration::from_secs(60))
    }

    /// The file behind what `role` plays, if it comes from the cache.
    pub(crate) fn served(&self, role: HandleRole) -> Option<Arc<Asset>> {
        let token = lock(&self.handles).get(&role).cloned()?;
        self.proxy.get()?.asset(&token)
    }

    /// Registers `asset` for `role`, revoking whatever held that role before.
    pub(crate) async fn serve(&self, role: HandleRole, asset: Arc<Asset>) -> Result<String> {
        let proxy = self
            .proxy
            .get_or_try_init(|| Proxy::start(8))
            .await
            .map_err(Error::from)?;
        let handle = proxy
            .register(asset)
            .map_err(|e| Error::internal(e.to_string()))?;
        if role == HandleRole::Current {
            // What broke the stream before says nothing about this one.
            proxy.forget_problem();
        }
        if let Some(old) = lock(&self.handles).insert(role, handle.token) {
            proxy.revoke(&old);
        }
        Ok(handle.url)
    }

    /// Moves the handle held for `from` to `to` (the player moved on to the
    /// preloaded track by itself), revoking whatever `to` held.
    pub(crate) fn promote(&self, from: HandleRole, to: HandleRole) {
        let old = {
            let mut h = lock(&self.handles);
            match h.remove(&from) {
                Some(t) => h.insert(to, t),
                None => h.remove(&to),
            }
        };
        if let (Some(t), Some(p)) = (old, self.proxy.get()) {
            p.revoke(&t);
        }
    }

    /// Revokes the handle held for `role`, if any.
    pub(crate) fn release(&self, role: HandleRole) {
        let token = lock(&self.handles).remove(&role);
        if let (Some(t), Some(p)) = (token, self.proxy.get()) {
            p.revoke(&t);
        }
    }
}

/// Re-resolves the track when the cache asks (on open and once per expiry). The
/// first open reuses the stream the engine already resolved.
struct ResolverSource {
    registry: Weak<Registry>,
    track: TrackId,
    pref: AudioPreference,
    first: Mutex<Option<ResolvedStream>>,
}

#[async_trait]
impl Source for ResolverSource {
    async fn open(
        &self,
    ) -> std::result::Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        let seeded = lock(&self.first).take();
        let stream = match seeded {
            Some(s) => s,
            None => {
                let registry = self
                    .registry
                    .upgrade()
                    .ok_or_else(|| FetchError::Network("engine stopped".into()))?;
                registry
                    .resolve(&self.track, &self.pref)
                    .await
                    .map_err(|e| match e {
                        Error::Unavailable { .. }
                        | Error::NotFound { .. }
                        | Error::AuthRequired => FetchError::Denied(0),
                        Error::RateLimited { retry_after_ms } => FetchError::RateLimited {
                            retry_after: retry_after_ms.map(std::time::Duration::from_millis),
                        },
                        other => FetchError::Network(other.to_string()),
                    })?
            }
        };
        let content_length = stream
            .content_length
            .ok_or_else(|| FetchError::Protocol("stream length unknown".into()))?;
        let identity = AssetIdentity {
            source_key: format!("{}:{}", self.track, format_key(&stream)),
            content_length,
        };
        let mode = match stream.fetch {
            FetchStrategy::Resolver { .. } => {
                let fetcher = ResolverFetcher {
                    registry: self.registry.clone(),
                    track: self.track.clone(),
                    stream,
                };
                return Ok((identity, Arc::new(fetcher)));
            }
            FetchStrategy::RangeQuery { .. } => RangeMode::Query,
            _ => RangeMode::Header,
        };
        let fetcher = HttpFetcher::with_mode(http_client(), stream.url, stream.headers, mode);
        Ok((identity, Arc::new(fetcher)))
    }
}

/// Fetches through the resolver that found the stream.
struct ResolverFetcher {
    registry: Weak<Registry>,
    track: TrackId,
    stream: ResolvedStream,
}

#[async_trait]
impl ChunkFetcher for ResolverFetcher {
    async fn fetch(&self, start: u64, end: u64) -> std::result::Result<bytes::Bytes, FetchError> {
        let registry = self
            .registry
            .upgrade()
            .ok_or_else(|| FetchError::Network("engine stopped".into()))?;
        let bytes = registry
            .fetch(&self.track, &self.stream, start, end)
            .await
            .map_err(|e| match e {
                // Looks the song up again, maybe over another network.
                Error::BlockedByProvider { .. } => FetchError::Expired,
                Error::RateLimited { retry_after_ms } => FetchError::RateLimited {
                    retry_after: retry_after_ms.map(std::time::Duration::from_millis),
                },
                other => FetchError::Network(other.to_string()),
            })?;
        if bytes.len() as u64 != end - start + 1 {
            return Err(FetchError::Network("the piece came incomplete".into()));
        }
        Ok(bytes.into())
    }
}

/// Stable, filesystem-safe asset ID for a track in one format.
fn asset_id(track: &TrackId, stream: &ResolvedStream) -> String {
    hex(&format!("{track}|{}", format_key(stream)))
}

fn hex(raw: &str) -> String {
    raw.bytes().map(|b| format!("{b:02x}")).collect()
}

fn format_key(s: &ResolvedStream) -> String {
    format!(
        "{:?}-{:?}-{}",
        s.codec,
        s.container,
        s.bitrate_kbps.unwrap_or(0)
    )
}

fn extension(c: Container) -> &'static str {
    match c {
        Container::Webm => "webm",
        Container::M4a => "m4a",
        Container::Ogg => "ogg",
        Container::Mp3 => "mp3",
        Container::Flac => "flac",
        Container::Other => "bin",
    }
}

fn mime(c: Container, codec: AudioCodec) -> &'static str {
    match (c, codec) {
        (Container::Webm, _) => "audio/webm",
        (Container::M4a, _) => "audio/mp4",
        (Container::Ogg, _) => "audio/ogg",
        (Container::Mp3, _) | (_, AudioCodec::Mp3) => "audio/mpeg",
        (Container::Flac, _) | (_, AudioCodec::Flac) => "audio/flac",
        _ => "application/octet-stream",
    }
}

pub(crate) fn cache_error(e: &CacheError) -> Error {
    match e {
        CacheError::Fetch(FetchError::Network(m)) => Error::Network { message: m.clone() },
        CacheError::Fetch(FetchError::RateLimited { retry_after }) => Error::RateLimited {
            retry_after_ms: retry_after.map(|d| d.as_millis() as u64),
        },
        CacheError::Fetch(FetchError::Expired)
        | CacheError::Denied
        | CacheError::Fetch(FetchError::Denied(_)) => Error::Unavailable {
            reason: UnavailableReason::Other,
        },
        CacheError::Fetch(FetchError::Protocol(m)) | CacheError::Verify(m) => {
            Error::internal(m.clone())
        }
        CacheError::IdentityChanged => Error::Network {
            message: "the source changed; the download restarts".into(),
        },
        CacheError::OutOfRange => Error::invalid("read past end of file"),
        CacheError::Io(e) => Error::Io {
            message: e.to_string(),
        },
    }
}
