//! Shared cache and local proxy, tested against a controlled audio file (a generated
//! WAV) served by an in-memory origin and by a real local HTTP origin.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use music_cache::{
    Asset, AssetConfig, AssetIdentity, CacheError, ChunkFetcher, FetchError, HttpFetcher, Proxy,
    ProxyError, Source,
};

const CHUNK: u64 = 1024;

/// A short 8 kHz mono 16-bit sine WAV: about 11 chunks, the last one partial.
fn wav() -> Vec<u8> {
    let samples: Vec<i16> = (0..5300)
        .map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / 8000.0).sin() * 12000.0) as i16)
        .collect();
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&8000u32.to_le_bytes());
    v.extend_from_slice(&16000u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// In-memory origin with request counters and failure switches.
struct Origin {
    data: Mutex<Vec<u8>>,
    key: Mutex<String>,
    requests: AtomicUsize,
    opens: AtomicUsize,
    /// The next N fetches answer "expired".
    expire_next: AtomicUsize,
    delay: Duration,
}

impl Origin {
    fn new(data: Vec<u8>) -> Arc<Self> {
        Self::with_delay(data, Duration::ZERO)
    }
    fn with_delay(data: Vec<u8>, delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            data: Mutex::new(data),
            key: Mutex::new("test:track:251".into()),
            requests: AtomicUsize::new(0),
            opens: AtomicUsize::new(0),
            expire_next: AtomicUsize::new(0),
            delay,
        })
    }
    fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

struct MemSource(Arc<Origin>);
struct MemFetcher(Arc<Origin>);

#[async_trait]
impl Source for MemSource {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        self.0.opens.fetch_add(1, Ordering::SeqCst);
        let id = AssetIdentity {
            source_key: self.0.key.lock().unwrap().clone(),
            content_length: self.0.data.lock().unwrap().len() as u64,
        };
        Ok((id, Arc::new(MemFetcher(self.0.clone()))))
    }
}

#[async_trait]
impl ChunkFetcher for MemFetcher {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError> {
        self.0.requests.fetch_add(1, Ordering::SeqCst);
        if !self.0.delay.is_zero() {
            tokio::time::sleep(self.0.delay).await;
        }
        if take_one(&self.0.expire_next) {
            return Err(FetchError::Expired);
        }
        let data = self.0.data.lock().unwrap();
        Ok(Bytes::copy_from_slice(&data[start as usize..=end as usize]))
    }
}

/// Decrements the counter if it is above zero; returns whether it did.
/// (A compare-exchange loop: `fetch_update` is deprecated on newer toolchains.)
fn take_one(n: &AtomicUsize) -> bool {
    let mut cur = n.load(Ordering::SeqCst);
    while cur > 0 {
        match n.compare_exchange(cur, cur - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(actual) => cur = actual,
        }
    }
    false
}

fn cfg(dir: &std::path::Path) -> AssetConfig {
    AssetConfig {
        dir: dir.to_path_buf(),
        id: "track-1".into(),
        extension: "wav".into(),
        chunk_bytes: CHUNK,
        head_bytes: 0,
        mime: "audio/wav".into(),
    }
}

async fn open(dir: &std::path::Path, origin: &Arc<Origin>) -> Arc<Asset> {
    Asset::open(cfg(dir), Arc::new(MemSource(origin.clone())))
        .await
        .unwrap()
}

fn chunks(len: usize) -> usize {
    len.div_ceil(CHUNK as usize)
}

#[tokio::test]
async fn seek_first_then_save_fills_the_rest_without_refetching() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;

    // A seek into the middle fetches only that chunk.
    let got = asset.read(5000, 100).await.unwrap();
    assert_eq!(&got[..], &data[5000..5100]);
    assert_eq!(origin.requests(), 1);
    assert!(
        !dir.path().join("track-1.wav").exists(),
        "nothing published yet"
    );

    let path = asset.save().await.unwrap();
    assert_eq!(
        origin.requests(),
        chunks(data.len()),
        "each chunk fetched exactly once"
    );
    assert_eq!(std::fs::read(&path).unwrap(), data);
    assert!(!dir.path().join("track-1.part").exists());
    let p = asset.progress().await;
    assert!(p.published);
    assert_eq!(p.done, p.total);

    // Reads after publishing come from the published file.
    assert_eq!(&asset.read(0, 44).await.unwrap()[..], &data[..44]);
    assert_eq!(origin.requests(), chunks(data.len()));
}

#[tokio::test]
async fn killed_transfer_resumes_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    {
        let asset = open(dir.path(), &origin).await;
        asset.read(0, 3 * CHUNK).await.unwrap();
        assert_eq!(asset.progress().await.done, 3);
    } // dropped: simulates the app being killed

    let asset = open(dir.path(), &origin).await;
    assert_eq!(asset.progress().await.done, 3, "progress survived");
    asset.save().await.unwrap();
    assert_eq!(
        origin.requests(),
        chunks(data.len()),
        "no chunk fetched twice"
    );
    assert_eq!(std::fs::read(dir.path().join("track-1.wav")).unwrap(), data);
}

#[tokio::test]
async fn concurrent_reads_of_one_chunk_share_one_request() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::with_delay(data.clone(), Duration::from_millis(50));
    let asset = open(dir.path(), &origin).await;

    let reads: Vec<_> = (0..8)
        .map(|i| {
            let a = asset.clone();
            tokio::spawn(async move { a.read(2 * CHUNK + i * 10, 10).await })
        })
        .collect();
    for r in reads {
        r.await.unwrap().unwrap();
    }
    assert_eq!(origin.requests(), 1);
}

#[tokio::test]
async fn expired_link_is_refreshed_once_and_continues() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;
    asset.read(0, CHUNK).await.unwrap();

    origin.expire_next.store(1, Ordering::SeqCst);
    let got = asset.read(CHUNK, CHUNK).await.unwrap();
    assert_eq!(&got[..], &data[CHUNK as usize..2 * CHUNK as usize]);
    assert_eq!(origin.opens.load(Ordering::SeqCst), 2, "one refresh");
    assert_eq!(asset.progress().await.done, 2, "earlier chunk kept");
}

#[tokio::test]
async fn second_refusal_stops() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::new(wav());
    let asset = open(dir.path(), &origin).await;

    origin.expire_next.store(2, Ordering::SeqCst);
    let err = asset.read(0, 10).await.unwrap_err();
    assert!(matches!(err, CacheError::Denied), "got {err:?}");
    assert_eq!(
        origin.opens.load(Ordering::SeqCst),
        2,
        "refreshed only once"
    );
}

#[tokio::test]
async fn changed_source_restarts_the_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;
    asset.read(0, 2 * CHUNK).await.unwrap();

    // The refreshed link points at a different file.
    *origin.key.lock().unwrap() = "test:track:140".into();
    origin.expire_next.store(1, Ordering::SeqCst);
    let err = asset.read(3 * CHUNK, 10).await.unwrap_err();
    assert!(matches!(err, CacheError::IdentityChanged), "got {err:?}");
    assert_eq!(asset.progress().await.done, 0, "partial bytes discarded");

    // Reopening starts cleanly against the new identity.
    drop(asset);
    let asset = open(dir.path(), &origin).await;
    assert_eq!(asset.progress().await.done, 0);
    asset.save().await.unwrap();
    assert_eq!(std::fs::read(dir.path().join("track-1.wav")).unwrap(), data);
}

#[tokio::test]
async fn changed_source_recovers_without_reopening() {
    // Audit M8: the engine keeps handing back the same asset, so the asset itself
    // must adopt the new file, not keep failing against the old identity.
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;
    asset.read(0, CHUNK).await.unwrap();

    *origin.key.lock().unwrap() = "test:track:140".into();
    origin.expire_next.store(1, Ordering::SeqCst);
    let err = asset.read(CHUNK, 10).await.unwrap_err();
    assert!(matches!(err, CacheError::IdentityChanged), "got {err:?}");

    // The old link has expired by now, so the next read refreshes again.
    origin.expire_next.store(1, Ordering::SeqCst);
    let got = asset.read(0, CHUNK).await.unwrap();
    assert_eq!(&got[..], &data[..CHUNK as usize]);
    asset.save().await.unwrap();
    assert_eq!(std::fs::read(dir.path().join("track-1.wav")).unwrap(), data);
}

#[tokio::test]
async fn different_length_on_reopen_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    open(dir.path(), &origin)
        .await
        .read(0, CHUNK)
        .await
        .unwrap();

    let shorter = data[..data.len() - 500].to_vec();
    let origin2 = Origin::new(shorter.clone());
    let asset = open(dir.path(), &origin2).await;
    assert_eq!(asset.progress().await.done, 0);
    asset.save().await.unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("track-1.wav")).unwrap(),
        shorter
    );
}

#[tokio::test]
async fn crash_between_publish_and_progress_write_is_reconciled() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    open(dir.path(), &origin).await.save().await.unwrap();
    let before = origin.requests();

    // Lose the progress record, as if the app died right after the rename.
    std::fs::remove_file(dir.path().join("track-1.progress.json")).unwrap();
    let asset = open(dir.path(), &origin).await;
    let p = asset.progress().await;
    assert!(p.published);
    assert_eq!(&asset.read(100, 200).await.unwrap()[..], &data[100..300]);
    assert_eq!(origin.requests(), before, "nothing refetched");
    assert!(!dir.path().join("track-1.part").exists());
}

#[tokio::test]
async fn reads_past_the_end_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;
    let len = data.len() as u64;
    assert!(matches!(
        asset.read(len - 5, 10).await,
        Err(CacheError::OutOfRange)
    ));
    assert!(matches!(
        asset.read(u64::MAX, 2).await,
        Err(CacheError::OutOfRange)
    ));
    assert_eq!(origin.requests(), 0);
}

// ---------- local proxy ----------

async fn get(url: &str, range: Option<&str>) -> reqwest::Response {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut req = client.get(url);
    if let Some(r) = range {
        req = req.header("Range", r);
    }
    req.send().await.unwrap()
}

#[tokio::test]
async fn proxy_serves_ranges_and_revokes_handles() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let len = data.len();
    let origin = Origin::new(data.clone());
    let asset = open(dir.path(), &origin).await;
    let proxy = Proxy::start(4).await.unwrap();
    assert!(proxy.addr().ip().is_loopback());
    let h = proxy.register(asset).unwrap();
    assert!(
        !h.url.contains("test:track"),
        "the URL carries only the token"
    );

    // Seek: a range in the middle fetches only the chunks it covers.
    let r = get(&h.url, Some("bytes=5000-5999")).await;
    assert_eq!(r.status(), 206);
    assert_eq!(
        r.headers()["content-range"],
        format!("bytes 5000-5999/{len}")
    );
    assert_eq!(r.headers()["content-type"], "audio/wav");
    assert_eq!(r.headers()["accept-ranges"], "bytes");
    assert_eq!(&r.bytes().await.unwrap()[..], &data[5000..6000]);
    assert_eq!(origin.requests(), 2, "chunks 4 and 5 only");

    let r = get(&h.url, Some("bytes=-100")).await;
    assert_eq!(r.status(), 206);
    assert_eq!(&r.bytes().await.unwrap()[..], &data[len - 100..]);

    let r = get(&h.url, Some(&format!("bytes={len}-"))).await;
    assert_eq!(r.status(), 416);
    assert_eq!(r.headers()["content-range"], format!("bytes */{len}"));

    let r = get(&h.url, None).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-length"], len.to_string());
    assert_eq!(&r.bytes().await.unwrap()[..], &data[..]);
    assert_eq!(
        origin.requests(),
        chunks(len),
        "playback filled each chunk once"
    );

    assert!(proxy.revoke(&h.token));
    assert_eq!(get(&h.url, None).await.status(), 404);
    let unknown = format!("http://{}/a/{}", proxy.addr(), "0".repeat(32));
    assert_eq!(get(&unknown, None).await.status(), 404);
}

#[tokio::test]
async fn proxy_limits_open_handles() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::new(wav());
    let asset = open(dir.path(), &origin).await;
    let proxy = Proxy::start(2).await.unwrap();
    let a = proxy.register(asset.clone()).unwrap();
    let b = proxy.register(asset.clone()).unwrap();
    assert_ne!(a.token, b.token);
    assert!(matches!(
        proxy.register(asset.clone()),
        Err(ProxyError::Full(2))
    ));
    proxy.revoke(&a.token);
    proxy.register(asset).unwrap();
    assert_eq!(proxy.open_handles(), 2);
}

// ---------- real HTTP origin ----------

/// A tiny local origin that honours `Range`, counts requests and can expire once.
mod http_origin {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use axum::routing::get;

    pub struct Served {
        pub data: Vec<u8>,
        pub requests: AtomicUsize,
        pub expire_next: AtomicUsize,
    }

    async fn file(State(s): State<Arc<Served>>, headers: HeaderMap) -> Response {
        s.requests.fetch_add(1, Ordering::SeqCst);
        if super::take_one(&s.expire_next) {
            return StatusCode::FORBIDDEN.into_response();
        }
        let range = headers
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split_once('-'))
            .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
        match range {
            Some((a, b)) => {
                let b = b.min(s.data.len() - 1);
                (
                    StatusCode::PARTIAL_CONTENT,
                    [(
                        header::CONTENT_RANGE,
                        format!("bytes {a}-{b}/{}", s.data.len()),
                    )],
                    s.data[a..=b].to_vec(),
                )
                    .into_response()
            }
            None => s.data.clone().into_response(),
        }
    }

    pub async fn start(data: Vec<u8>) -> (String, Arc<Served>) {
        let served = Arc::new(Served {
            data,
            requests: AtomicUsize::new(0),
            expire_next: AtomicUsize::new(0),
        });
        let app = Router::new()
            .route("/audio", get(file))
            .with_state(served.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}/audio"), served)
    }
}

struct HttpSource {
    url: String,
    len: u64,
    opens: AtomicUsize,
}

#[async_trait]
impl Source for HttpSource {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let id = AssetIdentity {
            source_key: "test:http".into(),
            content_length: self.len,
        };
        Ok((
            id,
            Arc::new(HttpFetcher::new(client, self.url.clone(), vec![])),
        ))
    }
}

#[tokio::test]
async fn http_fetcher_end_to_end_with_expiry_and_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let (url, served) = http_origin::start(data.clone()).await;
    let fetcher = HttpFetcher::new(reqwest::Client::new(), url.clone(), vec![]);
    assert!(
        !format!("{fetcher:?}").contains("127.0.0.1"),
        "URL is redacted in logs"
    );

    let source = Arc::new(HttpSource {
        url,
        len: data.len() as u64,
        opens: AtomicUsize::new(0),
    });
    let asset = Asset::open(cfg(dir.path()), source.clone()).await.unwrap();
    let proxy = Proxy::start(4).await.unwrap();
    let h = proxy.register(asset.clone()).unwrap();

    let r = get(&h.url, Some("bytes=3000-3499")).await;
    assert_eq!(&r.bytes().await.unwrap()[..], &data[3000..3500]);

    served.expire_next.store(1, Ordering::SeqCst);
    let path = asset.save().await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), data);
    assert_eq!(
        source.opens.load(Ordering::SeqCst),
        2,
        "refreshed once after the 403"
    );
    // One expired attempt plus one request per chunk.
    assert_eq!(
        served.requests.load(Ordering::SeqCst),
        chunks(data.len()) + 1
    );
}

#[tokio::test]
async fn same_length_damage_is_detected_and_refetched() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let path = open(dir.path(), &origin).await.save().await.unwrap();

    // Flip one byte without changing the length.
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&path, &bytes).unwrap();

    let before = origin.requests();
    let asset = open(dir.path(), &origin).await;
    assert!(
        !asset.progress().await.published,
        "damaged file isn't trusted"
    );
    assert_eq!(
        &asset.read(last as u64, 1).await.unwrap()[..],
        &data[last..],
        "the right byte comes back"
    );
    assert!(
        origin.requests() > before,
        "the damaged part was fetched again"
    );
    let again = asset.save().await.unwrap();
    assert_eq!(std::fs::read(again).unwrap(), data);
}

#[tokio::test]
async fn a_published_file_with_no_checksum_on_record_is_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    open(dir.path(), &origin).await.save().await.unwrap();
    // Lose both records: nothing vouches for the file any more.
    std::fs::remove_file(dir.path().join("track-1.progress.json")).unwrap();
    std::fs::remove_file(dir.path().join("track-1.sha256")).unwrap();
    let asset = open(dir.path(), &origin).await;
    assert!(!asset.progress().await.published);
    assert_eq!(std::fs::read(asset.save().await.unwrap()).unwrap(), data);
}

#[tokio::test]
async fn an_intact_saved_file_reopens_without_refetching() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    open(dir.path(), &origin).await.save().await.unwrap();
    let before = origin.requests();
    let asset = open(dir.path(), &origin).await;
    assert!(asset.progress().await.published);
    assert_eq!(&asset.read(0, 64).await.unwrap()[..], &data[..64]);
    assert_eq!(origin.requests(), before);
}

/// Origin whose fetch time grows with the size asked for (1 ms per 8 bytes), like a
/// throttled stream, and which can serve a different first piece to simulate a source
/// that changed between the head request and chunk 0.
struct SlowOrigin {
    data: Vec<u8>,
    requests: AtomicUsize,
    corrupt_head: bool,
}

struct SlowSource(Arc<SlowOrigin>);

#[async_trait]
impl Source for SlowSource {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        let id = AssetIdentity {
            source_key: "test:slow".into(),
            content_length: self.0.data.len() as u64,
        };
        Ok((id, Arc::new(SlowFetcher(self.0.clone()))))
    }
}

struct SlowFetcher(Arc<SlowOrigin>);

#[async_trait]
impl ChunkFetcher for SlowFetcher {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError> {
        self.0.requests.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis((end - start + 1) / 8)).await;
        let mut b = self.0.data[start as usize..=end as usize].to_vec();
        if self.0.corrupt_head && start == 0 && (end + 1) < CHUNK {
            b[0] ^= 0xff;
        }
        Ok(Bytes::from(b))
    }
}

async fn open_slow(dir: &std::path::Path, origin: &Arc<SlowOrigin>) -> Arc<Asset> {
    let cfg = AssetConfig {
        head_bytes: HEAD,
        ..cfg(dir)
    };
    Asset::open(cfg, Arc::new(SlowSource(origin.clone())))
        .await
        .unwrap()
}

const HEAD: u64 = 256;

fn slow(corrupt_head: bool) -> Arc<SlowOrigin> {
    Arc::new(SlowOrigin {
        data: wav(),
        requests: AtomicUsize::new(0),
        corrupt_head,
    })
}

#[tokio::test]
async fn head_arrives_before_chunk_zero_and_matches_it() {
    let dir = tempfile::tempdir().unwrap();
    let origin = slow(false);
    let asset = open_slow(dir.path(), &origin).await;
    assert_eq!(asset.head_len().await, HEAD);

    let t = std::time::Instant::now();
    let early = asset.read_head(0, HEAD).await.unwrap();
    let head_time = t.elapsed();
    assert_eq!(&early[..], &origin.data[..HEAD as usize]);
    // A 1024-byte chunk takes 128 ms here; the 256-byte head about 32 ms.
    assert!(
        head_time < Duration::from_millis(100),
        "head took {head_time:?}"
    );

    // The rest of chunk 0 was already being fetched in the background.
    let rest = asset.read(HEAD, CHUNK - HEAD).await.unwrap();
    assert_eq!(&rest[..], &origin.data[HEAD as usize..CHUNK as usize]);
    assert_eq!(origin.requests.load(Ordering::SeqCst), 2, "head + chunk 0");

    // Once chunk 0 is cached, reads of the head come from disk.
    asset.read_head(0, 10).await.unwrap();
    assert_eq!(origin.requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn head_is_off_when_disabled_or_not_smaller_than_a_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::new(wav());
    let asset = open(dir.path(), &origin).await; // head_bytes: 0
    assert_eq!(asset.head_len().await, 0);
    asset.read_head(0, 100).await.unwrap();
    assert_eq!(origin.requests(), 1, "plain chunk 0 only");

    let dir = tempfile::tempdir().unwrap();
    let cfg = AssetConfig {
        head_bytes: CHUNK,
        ..cfg(dir.path())
    };
    let asset = Asset::open(cfg, Arc::new(MemSource(Origin::new(wav()))))
        .await
        .unwrap();
    assert_eq!(asset.head_len().await, 0);
}

#[tokio::test]
async fn chunk_zero_that_differs_from_the_head_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let origin = slow(true);
    let asset = open_slow(dir.path(), &origin).await;
    let proxy = Proxy::start(4).await.unwrap();
    let h = proxy.register(asset.clone()).unwrap();

    // The stream sent the (wrong) head, then must stop rather than continue with the
    // real file: the body ends in an error, never as a complete spliced file.
    let r = get(&h.url, None).await;
    assert_eq!(r.status(), 200);
    assert!(r.bytes().await.is_err(), "a spliced body must not complete");
    assert_eq!(asset.head_epoch(), 1);

    // The next attempt (the engine's retry) starts clean and gets the real file.
    let again = asset.read(0, CHUNK).await.unwrap();
    assert_eq!(&again[..], &origin.data[..CHUNK as usize]);
    let r = get(&h.url, None).await;
    assert_eq!(&r.bytes().await.unwrap()[..], &origin.data[..]);
}

#[tokio::test]
async fn proxy_serves_the_head_first_and_the_whole_file_intact() {
    let dir = tempfile::tempdir().unwrap();
    let origin = slow(false);
    let asset = open_slow(dir.path(), &origin).await;
    let proxy = Proxy::start(4).await.unwrap();
    let h = proxy.register(asset).unwrap();

    let r = get(&h.url, None).await;
    assert_eq!(r.status(), 200);
    assert_eq!(&r.bytes().await.unwrap()[..], &origin.data[..]);
    assert_eq!(
        origin.requests.load(Ordering::SeqCst),
        chunks(origin.data.len()) + 1,
        "one extra request: the head"
    );

    // A seek past the head is unchanged.
    let r = get(&h.url, Some("bytes=5000-5099")).await;
    assert_eq!(&r.bytes().await.unwrap()[..], &origin.data[5000..5100]);
}

/// An origin whose file can be swapped, where every fetcher keeps serving the file
/// it was opened for (like a signed link), and one chunk can be held mid-download.
struct Swappable {
    current: Mutex<(String, Vec<u8>)>,
    /// Chunk start offset to hold until `gate` is notified.
    hold: Mutex<Option<u64>>,
    gate: tokio::sync::Notify,
    holding: tokio::sync::Notify,
}

struct SwapSource(Arc<Swappable>);
struct SwapFetcher {
    origin: Arc<Swappable>,
    key: String,
    data: Vec<u8>,
}

#[async_trait]
impl Source for SwapSource {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        let (key, data) = self.0.current.lock().unwrap().clone();
        let id = AssetIdentity {
            source_key: key.clone(),
            content_length: data.len() as u64,
        };
        let f = SwapFetcher {
            origin: self.0.clone(),
            key,
            data,
        };
        Ok((id, Arc::new(f)))
    }
}

#[async_trait]
impl ChunkFetcher for SwapFetcher {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError> {
        if self.origin.current.lock().unwrap().0 != self.key {
            return Err(FetchError::Expired);
        }
        let held = *self.origin.hold.lock().unwrap() == Some(start);
        if held {
            self.origin.holding.notify_one();
            self.origin.gate.notified().await;
        }
        Ok(Bytes::copy_from_slice(
            &self.data[start as usize..=end as usize],
        ))
    }
}

/// Audit of PR 60: a chunk of the old file that finishes downloading after the
/// source changed must not end up in the new file, whatever the new file's size.
async fn swap_mid_download(new_len: usize) {
    let dir = tempfile::tempdir().unwrap();
    let old = wav();
    let new: Vec<u8> = (0..new_len).map(|i| (i % 251) as u8).collect();
    let origin = Arc::new(Swappable {
        current: Mutex::new(("v1".into(), old.clone())),
        hold: Mutex::new(Some(5 * CHUNK)),
        gate: tokio::sync::Notify::new(),
        holding: tokio::sync::Notify::new(),
    });
    let asset = Asset::open(cfg(dir.path()), Arc::new(SwapSource(origin.clone())))
        .await
        .unwrap();

    // Chunk 5 of the old file starts downloading and stalls.
    let slow = {
        let asset = asset.clone();
        tokio::spawn(async move { asset.read(5 * CHUNK, 10).await })
    };
    origin.holding.notified().await;
    *origin.hold.lock().unwrap() = None;

    // The file changes at the source; the next fetch finds out and adopts it.
    *origin.current.lock().unwrap() = ("v2".into(), new.clone());
    let err = asset.read(CHUNK, 10).await.unwrap_err();
    assert!(matches!(err, CacheError::IdentityChanged), "got {err:?}");

    // The stalled old chunk arrives now and must be dropped.
    origin.gate.notify_one();
    let late = slow.await.unwrap();
    assert!(late.is_err(), "an old-file read must not succeed: {late:?}");

    assert_eq!(asset.len().await, new_len as u64);
    let got = asset.read(5 * CHUNK, 10).await.unwrap();
    assert_eq!(&got[..], &new[5 * CHUNK as usize..5 * CHUNK as usize + 10]);
    let path = asset.save().await.unwrap();
    assert_eq!(
        std::fs::read(path).unwrap(),
        new,
        "saved copy is the new file"
    );
}

#[tokio::test]
async fn an_old_chunk_in_flight_is_dropped_when_the_file_changes() {
    swap_mid_download(wav().len()).await;
}

#[tokio::test]
async fn a_changed_file_of_a_different_size_plays_and_saves() {
    swap_mid_download(wav().len() + 5 * CHUNK as usize + 17).await;
    swap_mid_download(7 * CHUNK as usize - 3).await;
}

#[tokio::test]
async fn damaged_pieces_of_an_unfinished_file_are_fetched_again() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = wav();
    let origin = Origin::new(bytes.clone());
    let a = open(dir.path(), &origin).await;
    a.read(0, 3 * CHUNK).await.unwrap();
    drop(a);
    let part = dir.path().join("track-1.part");
    let mut data = std::fs::read(&part).unwrap();
    for at in [5, CHUNK as usize + 5] {
        data[at] ^= 1;
    }
    std::fs::write(&part, data).unwrap();

    let before = origin.requests.load(Ordering::SeqCst);
    let a = open(dir.path(), &origin).await;
    let got = a.read(0, 3 * CHUNK).await.unwrap();
    assert!(got == bytes[..3 * CHUNK as usize]);
    let fetched = origin.requests.load(Ordering::SeqCst) - before;
    assert_eq!(fetched, 2, "only the damaged ones");
    assert_eq!(std::fs::read(a.save().await.unwrap()).unwrap(), bytes);
    drop(a);

    // Progress kept by an older version says nothing about what is on disk.
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), &origin).await;
    a.read(0, 2 * CHUNK).await.unwrap();
    drop(a);
    let progress = dir.path().join("track-1.progress.json");
    let mut old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&progress).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("chunk_sha256").unwrap();
    std::fs::write(&progress, old.to_string()).unwrap();
    std::fs::write(dir.path().join("track-1.part"), vec![0; bytes.len()]).unwrap();
    let a = open(dir.path(), &origin).await;
    assert!(a.read(0, 2 * CHUNK).await.unwrap() == bytes[..2 * CHUNK as usize]);
}

#[tokio::test]
async fn a_finished_file_from_another_source_is_not_reused() {
    let sidecar = |d: &std::path::Path| d.join("track-1.sha256");
    // With and without the progress file, which may be lost.
    for keep_progress in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let origin = Origin::new(wav());
        open(dir.path(), &origin).await.save().await.unwrap();
        if !keep_progress {
            std::fs::remove_file(dir.path().join("track-1.progress.json")).unwrap();
        }
        *origin.key.lock().unwrap() = "another:source:1".into();
        origin.data.lock().unwrap()[100] ^= 1;
        let a = open(dir.path(), &origin).await;
        let got = a.read(100, 1).await.unwrap();
        assert_eq!(got[0], origin.data.lock().unwrap()[100], "{keep_progress}");
        a.save().await.unwrap();
        assert!(a.progress().await.published);
    }
    // A sidecar from before the source was noted still vouches for its file.
    let dir = tempfile::tempdir().unwrap();
    let origin = Origin::new(wav());
    open(dir.path(), &origin).await.save().await.unwrap();
    std::fs::remove_file(dir.path().join("track-1.progress.json")).unwrap();
    let digest = std::fs::read_to_string(sidecar(dir.path())).unwrap();
    std::fs::write(sidecar(dir.path()), digest.lines().next().unwrap()).unwrap();
    let a = open(dir.path(), &origin).await;
    assert!(a.progress().await.published);
}

/// The player couldn't make sense of a file that arrived and was kept without a fault.
#[tokio::test]
async fn starting_over_fetches_every_byte_again() {
    let dir = tempfile::tempdir().unwrap();
    for finished in [false, true] {
        let origin = Origin::new(vec![7; 3000]);
        let asset = open(dir.path(), &origin).await;
        if finished {
            asset.save().await.unwrap();
        } else {
            asset.read(0, 2000).await.unwrap();
        }
        let epoch = asset.head_epoch();
        *origin.data.lock().unwrap() = wav()[..3000].to_vec();
        asset.start_over().await.unwrap();
        assert_ne!(asset.head_epoch(), epoch, "a stream under way must stop");
        assert_eq!(asset.progress().await.done, 0);
        assert_eq!(asset.read(0, 3000).await.unwrap(), wav()[..3000]);
        asset.save().await.unwrap();
        drop(asset);
        let again = open(dir.path(), &origin).await;
        assert_eq!(again.read(0, 3000).await.unwrap(), wav()[..3000]);
        again.start_over().await.unwrap();
    }
}

#[tokio::test]
async fn a_rate_limit_says_how_long_to_wait() {
    use axum::http::{StatusCode, header};
    let app = axum::Router::new().route(
        "/{wait}",
        axum::routing::get(
            |axum::extract::Path(w): axum::extract::Path<String>| async move {
                (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, w)])
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    for (wait, expected) in [("120", Some(Duration::from_secs(120))), ("soon", None)] {
        let f = HttpFetcher::new(
            music_cache::http_client(),
            format!("http://{addr}/{wait}"),
            vec![],
        );
        match f.fetch(0, 9).await {
            Err(FetchError::RateLimited { retry_after }) => assert_eq!(retry_after, expected),
            other => panic!("{other:?}"),
        }
    }
}

#[tokio::test]
async fn published_same_length_damage_is_not_returned_by_save_or_read() {
    let d = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = open(d.path(), &origin).await;
    let path = asset.save().await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), data);
    let mut damaged = data.clone();
    damaged[1025] ^= 1;
    std::fs::write(&path, damaged).unwrap();

    let saved = asset.save().await;
    let read = asset.read(1025, 1).await;
    let save_ok = match saved {
        Ok(path) => std::fs::read(path).unwrap() == data,
        _ => true,
    };
    let read_ok = read.map_or(true, |bytes| bytes.as_ref() == &data[1025..1026]);
    assert!(
        save_ok && read_ok,
        "safe save={save_ok}, safe read={read_ok}"
    );
}

async fn damaged(origin: &Arc<Origin>, dir: &std::path::Path) -> Arc<Asset> {
    let asset = open(dir, origin).await;
    let path = asset.save().await.unwrap();
    let mut raw = std::fs::read(&path).unwrap();
    raw[5 * CHUNK as usize + 3] ^= 0x55;
    std::fs::write(&path, raw).unwrap();
    asset
}

async fn is_whole(asset: &Asset, data: &[u8], about: &str) {
    for i in 0..chunks(data.len()) as u64 {
        let got = asset.read(i * CHUNK, 10).await;
        let got = got.unwrap_or_else(|e| panic!("chunk {i}, {about}: {e}"));
        assert_eq!(&got[..], &data[(i * CHUNK) as usize..][..10], "{about}");
    }
    let path = asset.save().await.unwrap();
    assert!(std::fs::read(path).unwrap() == data, "{about}");
}

/// The storage is full just as damage is found.
#[tokio::test]
async fn a_repair_that_cannot_be_noted_can_be_done_later() {
    let dir = tempfile::tempdir().unwrap();
    let data = wav();
    let origin = Origin::new(data.clone());
    let asset = damaged(&origin, dir.path()).await;
    // Writing the progress file fails.
    let tmp = dir.path().join("track-1.progress.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(asset.read(5 * CHUNK, 10).await.is_err());
    std::fs::remove_dir(&tmp).unwrap();
    is_whole(&asset, &data, "with room again").await;
}

/// The player closes its connection, as it does for every jump, at any point of a repair.
#[tokio::test]
async fn a_read_dropped_during_a_repair_does_not_break_the_song() {
    for polls in 1..60 {
        let dir = tempfile::tempdir().unwrap();
        let data = wav();
        let origin = Origin::new(data.clone());
        let asset = damaged(&origin, dir.path()).await;
        let mut read = Box::pin(asset.read(5 * CHUNK, 10));
        let mut done = false;
        for _ in 0..polls {
            let once = std::future::poll_fn(|cx| {
                std::task::Poll::Ready(std::future::Future::poll(read.as_mut(), cx))
            });
            done = once.await.is_ready();
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
        drop(read);
        is_whole(&asset, &data, &format!("dropped after {polls} polls")).await;
        if done {
            return;
        }
    }
    panic!("the repair never got done");
}
