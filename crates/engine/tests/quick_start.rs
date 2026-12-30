//! A chosen song starts without a lookup when an earlier one will do, and never in a lower
//! quality because of that.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use music_core::*;
use music_engine::{DataSaverMode, Engine, PlayerCommands, Registry, now_unix_ms};

const CHUNK: u64 = 1024;
const BEST: usize = 6000;
const SMALL: usize = 2500;
const HOUR: u64 = 3_600_000;

/// A catalogue with every song in two sizes. Each lookup makes a new link.
struct Catalogue {
    origin: String,
    lookups: Mutex<Vec<String>>,
    /// How long links last.
    lasts_ms: AtomicU64,
    /// Links up to this number are refused.
    refused_up_to: AtomicUsize,
}

async fn serve(
    State(c): State<Arc<Mutex<Option<Arc<Catalogue>>>>>,
    Path((number, size)): Path<(usize, String)>,
    headers: HeaderMap,
) -> Response {
    let c = c.lock().unwrap().clone().unwrap();
    if number <= c.refused_up_to.load(SeqCst) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let len = if size == "best" { BEST } else { SMALL };
    let range = headers[header::RANGE].to_str().unwrap();
    let (a, b) = range["bytes=".len()..].split_once('-').unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let part = format!("bytes {a}-{b}/{len}");
    let body = vec![7u8; b - a + 1];
    (
        StatusCode::PARTIAL_CONTENT,
        [(header::CONTENT_RANGE, part)],
        body,
    )
        .into_response()
}

#[async_trait]
impl StreamResolver for Catalogue {
    fn id(&self) -> &str {
        "catalogue"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let number = {
            let mut l = self.lookups.lock().unwrap();
            l.push(t.local().into());
            l.len()
        };
        tokio::time::sleep(Duration::from_millis(20)).await;
        let (size, len, kbps) = match pref.max_bitrate_kbps {
            None => ("best", BEST, 160),
            Some(_) => ("small", SMALL, 70),
        };
        Ok(ResolvedStream {
            url: format!("{}/{number}/{size}", self.origin),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(kbps),
            content_length: Some(len as u64),
            expires_at_unix_ms: Some(now_unix_ms() + self.lasts_ms.load(SeqCst)),
            fetch: FetchStrategy::RangeHeader { chunk_bytes: CHUNK },
            loudness_db: None,
            resolved_by: "test".into(),
        })
    }
}

fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
        "duration_ms": 200_000, "track_number": null, "disc_number": null, "year": null,
        "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
    }))
    .unwrap()
}

struct Setup {
    engine: Engine,
    cmds: PlayerCommands,
    songs: Arc<Catalogue>,
    _dir: tempfile::TempDir,
}

async fn setup() -> Setup {
    let shared = Arc::new(Mutex::new(None));
    let app = Router::new()
        .route("/{number}/{size}", get(serve))
        .with_state(shared.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let songs = Arc::new(Catalogue {
        origin: format!("http://{}", listener.local_addr().unwrap()),
        lookups: Mutex::default(),
        lasts_ms: (6 * HOUR).into(),
        refused_up_to: 0.into(),
    });
    *shared.lock().unwrap() = Some(songs.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.path().join("data"),
        cache_dir: dir.path().join("cache"),
        music_root: dir.path().join("music"),
        library_dirs: vec![],
    };
    std::fs::create_dir_all(&env.data_dir).unwrap();
    let reg = Registry::new().with_resolver(songs.clone()).unwrap();
    let (engine, cmds) = Engine::new(env, reg);
    engine.remember(&["a", "b", "c"].map(track));
    Setup {
        engine,
        cmds,
        songs,
        _dir: dir,
    }
}

impl Setup {
    /// Chooses songs like a tap in a list does, and returns what the player gets.
    async fn tap(&mut self, songs: &[&str]) -> StreamLocation {
        let ids: Vec<TrackId> = songs.iter().map(|s| track(s).id).collect();
        self.engine.play_tracks(&ids, 0).await.unwrap();
        self.until(|c| match c {
            PlayerCommand::Load { location, .. } => Some(location),
            _ => None,
        })
        .await
    }

    async fn until<T>(&mut self, pick: impl Fn(PlayerCommand) -> Option<T>) -> T {
        let wait = async {
            loop {
                if let Some(t) = pick(self.cmds.0.recv().await.unwrap()) {
                    return t;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("the player heard nothing")
    }

    fn lookups(&self, song: &str) -> usize {
        let l = self.songs.lookups.lock().unwrap();
        l.iter().filter(|s| *s == song).count()
    }
}

async fn read(l: &StreamLocation, range: &str) -> usize {
    let StreamLocation::Proxied { url, .. } = l else {
        panic!("expected a stream, got {l:?}")
    };
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let r = client.get(url).header("Range", range).send().await.unwrap();
    r.bytes().await.unwrap().len()
}

fn file_len(l: &StreamLocation) -> usize {
    match l {
        StreamLocation::File { path } => std::fs::metadata(path).unwrap().len() as usize,
        other => panic!("expected the cached file, got {other:?}"),
    }
}

#[tokio::test]
async fn a_song_heard_in_full_plays_again_without_a_lookup() {
    let mut s = setup().await;
    s.songs.lasts_ms.store(0, SeqCst); // Links are of no use here.
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-").await, BEST);
    s.tap(&["b"]).await;
    assert_eq!(file_len(&s.tap(&["a"]).await), BEST);
    assert_eq!(s.lookups("a"), 1);
}

#[tokio::test]
async fn a_small_copy_is_not_used_when_the_best_quality_is_wanted() {
    let mut s = setup().await;
    s.engine.set_data_saver(DataSaverMode::Always).unwrap();
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-").await, SMALL);
    assert_eq!(file_len(&s.tap(&["a"]).await), SMALL);

    s.engine.set_data_saver(DataSaverMode::Off).unwrap();
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-").await, BEST);
    // Now both are there.
    assert_eq!(file_len(&s.tap(&["a"]).await), BEST);
    assert_eq!(s.lookups("a"), 2);
}

#[tokio::test]
async fn a_song_chosen_again_uses_the_link_there_is() {
    let mut s = setup().await;
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-99").await, 100);
    s.tap(&["b"]).await;
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=5000-5099").await, 100);
    assert_eq!(s.lookups("a"), 1);
}

#[tokio::test]
async fn the_song_prepared_as_next_is_ready_when_tapped() {
    let mut s = setup().await;
    s.tap(&["a", "b"]).await;
    s.until(|c| matches!(c, PlayerCommand::Preload { .. }).then_some(()))
        .await;
    s.tap(&["b"]).await;
    assert_eq!(s.lookups("b"), 1);
}

#[tokio::test]
async fn a_link_about_to_expire_is_not_used_again() {
    let mut s = setup().await;
    s.songs.lasts_ms.store(HOUR / 6, SeqCst);
    s.tap(&["a"]).await;
    s.tap(&["b"]).await;
    s.tap(&["a"]).await;
    assert_eq!(s.lookups("a"), 2);
}

#[tokio::test]
async fn a_remembered_link_that_is_refused_is_replaced() {
    let mut s = setup().await;
    s.tap(&["a"]).await;
    s.tap(&["b"]).await;
    s.songs.refused_up_to.store(1, SeqCst);
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-99").await, 100);
    assert_eq!(s.lookups("a"), 2);
    // The new one is remembered.
    s.tap(&["b"]).await;
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=3000-3099").await, 100);
    assert_eq!(s.lookups("a"), 2);
}

#[tokio::test]
async fn links_are_forgotten_when_the_network_changes_or_playing_fails() {
    let mut s = setup().await;
    s.tap(&["a"]).await;
    s.engine.set_on_mobile_data(true);
    s.tap(&["b"]).await;
    s.tap(&["a"]).await;
    assert_eq!(s.lookups("a"), 2);

    let entry = s.engine.queue_snapshot().entries[0].id;
    let broken = PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Forbidden,
        message: "HTTP 403".into(),
    };
    s.engine.on_player_event(broken).await.unwrap();
    s.until(|c| matches!(c, PlayerCommand::Load { .. }).then_some(()))
        .await;
    assert_eq!(s.lookups("a"), 3);
}

fn online(engine: &Engine, yes: bool) {
    engine.set_connection(music_engine::Connection {
        online: Some(yes),
        kind: "Wi-Fi".into(),
    });
}

fn unreadable(engine: &Engine) -> PlayerEvent {
    PlayerEvent::Error {
        entry: Some(engine.queue_snapshot().entries[0].id),
        kind: PlayerErrorKind::Decode,
        message: "Failed to recognize file format.".into(),
    }
}

/// Every byte arrived and was kept as sent, but the player can't make sense of them.
#[tokio::test]
async fn a_cached_copy_the_player_cannot_read_is_fetched_again_once() {
    let mut s = setup().await;
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-").await, BEST);
    s.tap(&["b"]).await;
    assert_eq!(file_len(&s.tap(&["a"]).await), BEST);

    // Without a network it can't be replaced, so it is kept.
    online(&s.engine, false);
    s.engine
        .on_player_event(unreadable(&s.engine))
        .await
        .unwrap();
    assert_eq!(s.engine.playback_state(), PlaybackState::Error);
    online(&s.engine, true);
    assert_eq!(file_len(&s.tap(&["a"]).await), BEST);

    s.engine
        .on_player_event(unreadable(&s.engine))
        .await
        .unwrap();
    let l = s
        .until(|c| match c {
            PlayerCommand::Load { location, .. } => Some(location),
            _ => None,
        })
        .await;
    assert_eq!(read(&l, "bytes=0-").await, BEST);
    assert_eq!(s.lookups("a"), 2);
    s.engine
        .on_player_event(unreadable(&s.engine))
        .await
        .unwrap();
    assert_eq!(s.engine.playback_state(), PlaybackState::Error);
}

/// Nothing about a cached copy needs a network, so its trouble isn't blamed on that.
#[tokio::test]
async fn a_cached_copy_that_stops_offline_is_tried_again_at_once() {
    let mut s = setup().await;
    let l = s.tap(&["a"]).await;
    assert_eq!(read(&l, "bytes=0-").await, BEST);
    s.tap(&["b"]).await;
    online(&s.engine, false);
    assert_eq!(file_len(&s.tap(&["a"]).await), BEST);
    let stopped = PlayerEvent::Error {
        entry: Some(s.engine.queue_snapshot().entries[0].id),
        kind: PlayerErrorKind::Other,
        message: "the audio output failed".into(),
    };
    s.engine.on_player_event(stopped).await.unwrap();
    let l = s
        .until(|c| match c {
            PlayerCommand::Load { location, .. } => Some(location),
            _ => None,
        })
        .await;
    assert_eq!(file_len(&l), BEST);
    assert_eq!(s.lookups("a"), 1);
}
