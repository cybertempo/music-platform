//! Storage that loses, shortens or damages files while they are used, and servers that send
//! something else than was asked for. Damaged audio must never be saved as good.
#![allow(clippy::unwrap_used)]
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use async_trait::async_trait;
use bytes::Bytes;
use music_cache::{
    Asset, AssetConfig, AssetIdentity, CacheError, ChunkFetcher, FetchError, HttpFetcher,
    RangeMode, Source,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CHUNK: u64 = 1024;

fn audio() -> Vec<u8> {
    (0..10_500u32).map(|i| (i % 251) as u8 + 1).collect()
}

struct Origin {
    data: Vec<u8>,
    down: AtomicBool,
    requests: AtomicUsize,
}

struct Fetcher(Arc<Origin>);

#[async_trait]
impl ChunkFetcher for Fetcher {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError> {
        if self.0.down.load(SeqCst) {
            return Err(FetchError::Network("down".into()));
        }
        self.0.requests.fetch_add(1, SeqCst);
        Ok(Bytes::copy_from_slice(
            &self.0.data[start as usize..=end as usize],
        ))
    }
}

struct Songs {
    origin: Arc<Origin>,
    length: u64,
}

#[async_trait]
impl Source for Songs {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        let identity = AssetIdentity {
            source_key: "test:song".into(),
            content_length: self.length,
        };
        Ok((identity, Arc::new(Fetcher(self.origin.clone()))))
    }
}

fn origin() -> Arc<Origin> {
    Arc::new(Origin {
        data: audio(),
        down: AtomicBool::new(false),
        requests: AtomicUsize::new(0),
    })
}

fn config(dir: &Path) -> AssetConfig {
    AssetConfig {
        dir: dir.to_owned(),
        id: "song".into(),
        extension: "webm".into(),
        chunk_bytes: CHUNK,
        chosen_for: "best".into(),
        mime: "audio/webm".into(),
    }
}

async fn open(dir: &Path, origin: &Arc<Origin>) -> Arc<Asset> {
    let source = Songs {
        origin: origin.clone(),
        length: origin.data.len() as u64,
    };
    Asset::open(config(dir), Arc::new(source)).await.unwrap()
}

fn part(dir: &Path) -> std::path::PathBuf {
    dir.join("song.part")
}

#[tokio::test]
async fn a_piece_damaged_before_saving_is_fetched_again() {
    // Any piece: the first, one in the middle, the short last one.
    for at in [5, 3 * 1024 + 7, 10_499] {
        let dir = tempfile::tempdir().unwrap();
        let o = origin();
        let a = open(dir.path(), &o).await;
        a.read(0, o.data.len() as u64).await.unwrap();
        let before = o.requests.load(SeqCst);
        let mut on_disk = std::fs::read(part(dir.path())).unwrap();
        on_disk[at] ^= 1;
        std::fs::write(part(dir.path()), on_disk).unwrap();
        let saved = a.save().await.unwrap();
        assert!(std::fs::read(saved).unwrap() == o.data, "at {at}");
        assert_eq!(o.requests.load(SeqCst), before + 1, "only that piece");
    }
}

#[tokio::test]
async fn a_damaged_piece_that_cant_be_fetched_again_is_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let o = origin();
    let a = open(dir.path(), &o).await;
    a.read(0, o.data.len() as u64).await.unwrap();
    let mut on_disk = std::fs::read(part(dir.path())).unwrap();
    on_disk[2000] = 0;
    std::fs::write(part(dir.path()), on_disk).unwrap();
    o.down.store(true, SeqCst);
    a.save().await.unwrap_err();
    assert!(!a.progress().await.published);
    assert!(!dir.path().join("song.webm").exists());
    o.down.store(false, SeqCst);
    assert!(std::fs::read(a.save().await.unwrap()).unwrap() == o.data);
}

#[tokio::test]
async fn a_cached_file_that_disappears_or_shrinks_is_made_again() {
    for shrink in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let o = origin();
        let a = open(dir.path(), &o).await;
        let harm = |p: &Path| match shrink {
            true => std::fs::write(p, &o.data[..3000]).unwrap(),
            false => std::fs::remove_file(p).unwrap(),
        };
        harm(&a.save().await.unwrap());
        assert!(std::fs::read(a.save().await.unwrap()).unwrap() == o.data);
        // And while it plays.
        harm(&a.save().await.unwrap());
        assert_eq!(a.read(9000, 100).await.unwrap(), o.data[9000..9100]);
        assert!(std::fs::read(a.save().await.unwrap()).unwrap() == o.data);
    }
}

#[tokio::test]
async fn a_shortened_partial_file_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let o = origin();
    let a = open(dir.path(), &o).await;
    a.read(0, 3000).await.unwrap();
    std::fs::write(part(dir.path()), []).unwrap();
    assert_eq!(a.read(0, 3000).await.unwrap(), o.data[..3000]);
    assert!(std::fs::read(a.save().await.unwrap()).unwrap() == o.data);
}

#[tokio::test]
async fn progress_that_doesnt_fit_the_file_is_not_believed() {
    for done in [vec![], vec![true; 3], vec![true; 40]] {
        let dir = tempfile::tempdir().unwrap();
        let o = origin();
        drop(open(dir.path(), &o).await);
        let file = dir.path().join("song.progress.json");
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        v["done"] = serde_json::json!(done);
        std::fs::write(&file, v.to_string()).unwrap();
        let a = open(dir.path(), &o).await;
        assert!(std::fs::read(a.save().await.unwrap()).unwrap() == o.data);
    }
}

#[tokio::test]
async fn a_file_without_a_checksum_stays_until_it_is_replaced_but_isnt_played() {
    let dir = tempfile::tempdir().unwrap();
    let o = origin();
    let saved = open(dir.path(), &o).await.save().await.unwrap();
    for lost in ["progress.json", "sha256"] {
        std::fs::remove_file(dir.path().join(format!("song.{lost}"))).unwrap();
    }
    o.down.store(true, SeqCst);
    let a = open(dir.path(), &o).await;
    assert!(saved.exists());
    a.read(0, 10).await.unwrap_err();
    a.save().await.unwrap_err();
    assert!(saved.exists());
    o.down.store(false, SeqCst);
    a.save().await.unwrap();
    assert!(a.progress().await.published);
}

#[tokio::test]
async fn an_open_song_is_not_pruned_even_if_the_list_is_old() {
    let dir = tempfile::tempdir().unwrap();
    let nothing = HashSet::new();
    let o = origin();
    let a = open(dir.path(), &o).await;
    a.read(0, 1).await.unwrap();
    let r = music_cache::prune(dir.path(), 0, &nothing).unwrap();
    assert_eq!(r.removed_assets, 0);
    assert!(r.kept_bytes > 0);
    a.read(0, 1).await.unwrap();
    // Two copies of it may be open; one closing doesn't give it up.
    drop(open(dir.path(), &o).await);
    music_cache::prune(dir.path(), 0, &nothing).unwrap();
    assert!(part(dir.path()).exists());
    drop(a);
    music_cache::prune(dir.path(), 0, &nothing).unwrap();
    assert!(!part(dir.path()).exists());
}

#[tokio::test]
async fn impossible_sizes_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (length, chunk_bytes) in [(u64::MAX, CHUNK), (1 << 40, 1), (5000, 0), (5000, u64::MAX)] {
        let source = Songs {
            origin: origin(),
            length,
        };
        let cfg = AssetConfig {
            chunk_bytes,
            ..config(dir.path())
        };
        let r = Asset::open(cfg, Arc::new(source)).await;
        assert!(matches!(r, Err(CacheError::Verify(_))), "{length}");
    }
}

/// Answers one request with `head`, then sends up to `bytes` counting bytes. Returns how
/// many it could send.
async fn serve(head: String, bytes: usize) -> (String, tokio::task::JoinHandle<usize>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/song", l.local_addr().unwrap());
    let sent = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let _ = s.read(&mut [0u8; 4096]).await.unwrap();
        s.write_all(head.as_bytes()).await.unwrap();
        let block: Vec<u8> = (0..50_200u32).map(|i| (i % 251) as u8).collect();
        let mut sent = 0;
        while sent < bytes {
            let n = block.len().min(bytes - sent);
            if s.write_all(&block[..n]).await.is_err() {
                break;
            }
            sent += n;
        }
        sent
    });
    (url, sent)
}

#[tokio::test]
async fn a_server_that_ignores_the_range_isnt_read_to_the_end() {
    let size = 251 * 4_000_000; // About 1 GB.
    let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {size}\r\n\r\n");
    let (url, sent) = serve(head, size).await;
    let f = HttpFetcher::new(reqwest::Client::new(), url, vec![]);
    let got = f.fetch(100_000, 100_999).await.unwrap();
    let want: Vec<u8> = (100_000..101_000u32).map(|i| (i % 251) as u8).collect();
    assert_eq!(got, want);
    drop(f);
    assert!(sent.await.unwrap() < size / 2, "it hung up early");
}

#[tokio::test]
async fn an_answer_that_doesnt_fit_the_request_is_refused() {
    let length = "content-length: 5000\r\n";
    for (mode, head) in [
        // More than was asked for.
        (RangeMode::Header, format!("HTTP/1.1 206 X\r\n{length}\r\n")),
        (RangeMode::Query, format!("HTTP/1.1 200 OK\r\n{length}\r\n")),
        // Another place in the file.
        (
            RangeMode::Header,
            "HTTP/1.1 206 X\r\ncontent-range: bytes 0-999/5000\r\ncontent-length: 1000\r\n\r\n"
                .into(),
        ),
    ] {
        let (url, _sent) = serve(head.clone(), 5000).await;
        let f = HttpFetcher::with_mode(reqwest::Client::new(), url, vec![], mode);
        let r = f.fetch(1000, 1999).await;
        assert!(matches!(r, Err(FetchError::Protocol(_))), "{head}: {r:?}");
    }
}
