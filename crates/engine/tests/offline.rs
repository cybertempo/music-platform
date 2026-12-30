//! Saved songs play with no network and are still there after a restart (audit H2).
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use music_core::*;
use music_engine::{Engine, Registry};

const LEN: usize = 5_000;

fn audio() -> Vec<u8> {
    (0..LEN as u32).map(|i| (i % 251) as u8).collect()
}

async fn serve(headers: HeaderMap) -> Response {
    let data = audio();
    let Some((a, b)) = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|s| s.split_once('-'))
    else {
        return data.into_response();
    };
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let b = b.min(LEN - 1);
    (
        StatusCode::PARTIAL_CONTENT,
        [(header::CONTENT_RANGE, format!("bytes {a}-{b}/{LEN}"))],
        data[a..=b].to_vec(),
    )
        .into_response()
}

/// Resolves to a local origin while online; reports Offline once switched off.
struct Resolver {
    url: String,
    online: Arc<AtomicBool>,
}

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "offline-test"
    }
    fn handles(&self, t: &TrackId) -> bool {
        t.source().as_str() == "fake"
    }
    async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        if !self.online.load(Ordering::SeqCst) {
            return Err(Error::Offline);
        }
        Ok(ResolvedStream {
            url: self.url.clone(),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: Some(LEN as u64),
            expires_at_unix_ms: None,
            fetch: FetchStrategy::RangeHeader { chunk_bytes: 1024 },
            loudness_db: None,
            resolved_by: "test".into(),
        })
    }
}

fn track(n: &str) -> Track {
    Track {
        id: format!("fake:{n}").parse().unwrap(),
        title: n.into(),
        artists: vec![],
        album: None,
        duration_ms: None,
        track_number: None,
        disc_number: None,
        year: None,
        isrc: None,
        artwork: vec![],
        bpm: None,
        loudness_db: None,
        explicit: false,
    }
}

fn env(dir: &std::path::Path) -> HostEnv {
    HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("music"),
        library_dirs: vec![],
    }
}

async fn origin() -> String {
    let app = Router::new().route("/audio", get(serve));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}/audio")
}

fn engine(
    dir: &std::path::Path,
    url: &str,
    online: &Arc<AtomicBool>,
) -> (Engine, music_engine::PlayerCommands) {
    let reg = Registry::new()
        .with_resolver(Arc::new(Resolver {
            url: url.to_owned(),
            online: online.clone(),
        }))
        .unwrap();
    Engine::new(env(dir), reg)
}

async fn next_load(cmds: &mut music_engine::PlayerCommands) -> PlayerCommand {
    loop {
        match cmds.0.recv().await.unwrap() {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload | PlayerCommand::Pause => {}
            other => return other,
        }
    }
}

#[tokio::test]
async fn a_saved_song_plays_offline_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let url = origin().await;
    let online = Arc::new(AtomicBool::new(true));
    let (first, _cmds) = engine(dir.path(), &url, &online);
    first.remember(&[track("a")]);
    let saved = first.save(&track("a").id).await.unwrap();
    assert!(
        saved.starts_with(dir.path().join("data")),
        "kept in the app's data folder, not the cache the system may clear"
    );
    drop(first);

    // The system clears the cache and the phone goes offline.
    std::fs::remove_dir_all(dir.path().join("cache")).unwrap();
    online.store(false, Ordering::SeqCst);
    let (engine, mut cmds) = engine(dir.path(), &url, &online);
    assert_eq!(engine.saved_tracks(), vec![track("a").id], "still listed");

    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    match next_load(&mut cmds).await {
        PlayerCommand::Load {
            location: StreamLocation::File { path },
            ..
        } => {
            assert_eq!(path, saved);
            assert_eq!(std::fs::read(path).unwrap(), audio());
        }
        other => panic!("expected the saved file, got {other:?}"),
    }
}

#[tokio::test]
async fn a_missing_or_damaged_saved_file_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let url = origin().await;
    let online = Arc::new(AtomicBool::new(true));
    let (engine, mut cmds) = engine(dir.path(), &url, &online);
    engine.remember(&[track("a")]);
    let saved = engine.save(&track("a").id).await.unwrap();

    // Cut short (a damaged copy): the whole one in the cache plays.
    std::fs::write(&saved, b"short").unwrap();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    match next_load(&mut cmds).await {
        PlayerCommand::Load {
            location: StreamLocation::File { path },
            ..
        } => {
            assert_ne!(path, saved);
            assert_eq!(std::fs::read(path).unwrap(), audio());
        }
        other => panic!("expected the cached copy, got {other:?}"),
    }

    // Without that one too, it is streamed again.
    std::fs::remove_dir_all(dir.path().join("cache")).unwrap();
    engine.play_entry(ids[0], 0).await.unwrap();
    match next_load(&mut cmds).await {
        PlayerCommand::Load {
            location: StreamLocation::Proxied { .. },
            ..
        } => {}
        other => panic!("expected streaming, got {other:?}"),
    }
}

#[tokio::test]
async fn saving_twice_keeps_one_copy() {
    let dir = tempfile::tempdir().unwrap();
    let url = origin().await;
    let online = Arc::new(AtomicBool::new(true));
    let (engine, _cmds) = engine(dir.path(), &url, &online);
    engine.remember(&[track("a")]);
    let one = engine.save(&track("a").id).await.unwrap();
    online.store(false, Ordering::SeqCst);
    let two = engine.save(&track("a").id).await.unwrap();
    assert_eq!(one, two, "the second save reuses the file, even offline");
    let files = std::fs::read_dir(dir.path().join("data/offline"))
        .unwrap()
        .count();
    assert_eq!(files, 1, "no leftover partial copies");
}

#[tokio::test]
async fn a_song_damaged_in_the_cache_is_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let url = origin().await;
    let online = Arc::new(AtomicBool::new(true));
    let (engine, _cmds) = engine(dir.path(), &url, &online);
    engine.remember(&[track("a")]);
    let saved = engine.save(&track("a").id).await.unwrap();
    std::fs::remove_file(&saved).unwrap();

    // Changed in place, with the same length, while the app is running.
    let mut damaged = 0;
    let mut dirs = vec![dir.path().join("cache")];
    while let Some(d) = dirs.pop() {
        for f in std::fs::read_dir(d).unwrap() {
            let p = f.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else if std::fs::read(&p).unwrap() == audio() {
                let mut data = audio();
                data[audio().len() / 2] ^= 1;
                std::fs::write(&p, data).unwrap();
                damaged += 1;
            }
        }
    }
    assert_eq!(damaged, 1);
    let saved = engine.save(&track("a").id).await.unwrap();
    assert!(std::fs::read(saved).unwrap() == audio());
}
