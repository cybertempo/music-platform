//! Data saver: what it changes while it is active, and that it changes nothing when off.
#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use music_core::*;
use music_engine::{DataSaverMode, Engine, LATE_PRELOAD_MS, PlayerCommands, Registry};

const CHUNK: u64 = 1024;
const BEST: usize = 6000;
const SMALL: usize = 2500;
const SONG_MS: u64 = 200_000;

async fn serve(len: usize, headers: HeaderMap) -> Response {
    let range = headers[header::RANGE].to_str().unwrap();
    let (a, b) = range
        .strip_prefix("bytes=")
        .unwrap()
        .split_once('-')
        .unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let b = b.min(len - 1);
    let part = format!("bytes {a}-{b}/{len}");
    (
        StatusCode::PARTIAL_CONTENT,
        [(header::CONTENT_RANGE, part)],
        vec![7u8; b - a + 1],
    )
        .into_response()
}

/// Has every song as a 160 and a 70 kbps version, like YouTube.
struct TwoVersions {
    origin: String,
    asked: Mutex<Vec<(String, Option<u32>)>>,
}

#[async_trait]
impl StreamResolver for TwoVersions {
    fn id(&self) -> &str {
        "two"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let cap = pref.max_bitrate_kbps;
        self.asked.lock().unwrap().push((t.local().into(), cap));
        let best = cap.is_none_or(|c| c >= 160);
        let (name, len, kbps) = if best {
            ("best", BEST, 160)
        } else {
            ("small", SMALL, 70)
        };
        Ok(ResolvedStream {
            url: format!("{}/{name}", self.origin),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(kbps),
            content_length: Some(len as u64),
            expires_at_unix_ms: None,
            fetch: FetchStrategy::RangeHeader { chunk_bytes: CHUNK },
            loudness_db: None,
            resolved_by: "test".into(),
        })
    }
}

impl TwoVersions {
    fn asked_for(&self, song: &str) -> Vec<Option<u32>> {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|(s, _)| s == song)
            .map(|(_, cap)| *cap)
            .collect()
    }
}

fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
        "duration_ms": SONG_MS, "track_number": null, "disc_number": null, "year": null,
        "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
    }))
    .unwrap()
}

struct Setup {
    engine: Engine,
    cmds: PlayerCommands,
    streams: Arc<TwoVersions>,
    dir: tempfile::TempDir,
}

fn open(
    dir: &std::path::Path,
    streams: &Arc<TwoVersions>,
    f: Features,
) -> (Engine, PlayerCommands) {
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("music"),
        library_dirs: vec![],
    };
    std::fs::create_dir_all(&env.data_dir).unwrap();
    let reg = Registry::new()
        .with_features(f)
        .with_resolver(streams.clone())
        .unwrap();
    Engine::new(env, reg)
}

async fn setup() -> Setup {
    setup_with_hook(|| {}).await
}

async fn setup_with_hook(hook: impl Fn() + Clone + Send + Sync + 'static) -> Setup {
    let app = Router::new()
        .route(
            "/best",
            get(move |h| {
                hook();
                serve(BEST, h)
            }),
        )
        .route("/small", get(|h| serve(SMALL, h)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let streams = Arc::new(TwoVersions {
        origin,
        asked: Mutex::default(),
    });
    let dir = tempfile::tempdir().unwrap();
    let (engine, cmds) = open(dir.path(), &streams, Features::default());
    Setup {
        engine,
        cmds,
        streams,
        dir,
    }
}

impl Setup {
    /// The next Load or Preload.
    async fn location(&mut self) -> StreamLocation {
        let wait = async {
            loop {
                match self.cmds.0.recv().await.unwrap() {
                    PlayerCommand::Load { location, .. }
                    | PlayerCommand::Preload { location, .. } => return location,
                    _ => {}
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("the player got a song")
    }

    async fn at(&self, entry: QueueEntryId, position_ms: u64) {
        let ev = PlayerEvent::Position {
            entry,
            position_ms,
            sampled_at_unix_ms: 0,
        };
        self.engine.on_player_event(ev).await.unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

fn kbps(l: &StreamLocation) -> Option<u32> {
    match l {
        StreamLocation::Proxied { stream, .. } | StreamLocation::Remote { stream } => {
            stream.bitrate_kbps
        }
        StreamLocation::File { .. } => None,
    }
}

#[tokio::test]
async fn off_by_default_even_on_mobile_data() {
    let mut s = setup().await;
    s.engine.set_on_mobile_data(true);
    assert!(!s.engine.data_saver().active);
    let ids = s.engine.enqueue(vec![track("a"), track("b")]);
    s.engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(kbps(&s.location().await), Some(160));
    assert_eq!(
        kbps(&s.location().await),
        Some(160),
        "next song, right away"
    );
}

#[tokio::test]
async fn follows_the_connection_and_survives_a_restart() {
    let mut s = setup().await;
    s.engine.set_data_saver(DataSaverMode::MobileData).unwrap();
    assert!(!s.engine.data_saver().active, "on Wi-Fi");
    s.engine.set_on_mobile_data(true);
    assert!(s.engine.data_saver().active);
    let ids = s.engine.enqueue(vec![track("a")]);
    s.engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(kbps(&s.location().await), Some(70));

    let (again, _cmds) = open(s.dir.path(), &s.streams, Features::default());
    assert_eq!(again.data_saver().mode, DataSaverMode::MobileData);
    let without = Features::default().without(Feature::DataSaver);
    let (off, _cmds) = open(s.dir.path(), &s.streams, without);
    off.set_on_mobile_data(true);
    assert!(!off.data_saver().active);
    assert!(off.set_data_saver(DataSaverMode::Always).is_err());
}

#[tokio::test]
async fn next_song_waits_until_near_the_end() {
    let mut s = setup().await;
    s.engine.set_data_saver(DataSaverMode::Always).unwrap();
    let ids = s.engine.enqueue(vec![track("a"), track("b")]);
    s.engine.play_entry(ids[0], 0).await.unwrap();
    s.location().await;
    s.at(ids[0], 60_000).await;
    assert!(s.streams.asked_for("b").is_empty(), "a skip would waste it");
    s.at(ids[0], SONG_MS - LATE_PRELOAD_MS + 500).await;
    assert_eq!(kbps(&s.location().await), Some(70));
    s.at(ids[0], SONG_MS - LATE_PRELOAD_MS + 1500).await;
    assert_eq!(s.streams.asked_for("b").len(), 1, "fetched once");
}

#[tokio::test]
async fn reaching_wifi_upgrades_the_next_song() {
    let mut s = setup().await;
    s.engine.set_data_saver(DataSaverMode::MobileData).unwrap();
    s.engine.set_on_mobile_data(true);
    let ids = s.engine.enqueue(vec![track("a"), track("b")]);
    s.engine.play_entry(ids[0], 0).await.unwrap();
    s.location().await;
    s.at(ids[0], SONG_MS - 20_000).await;
    assert_eq!(kbps(&s.location().await), Some(70));
    s.engine.set_on_mobile_data(false);
    assert_eq!(kbps(&s.location().await), Some(160));
}

#[tokio::test]
async fn plays_a_full_cached_copy_without_the_network() {
    let mut s = setup().await;
    let ids = s.engine.enqueue(vec![track("a")]);
    s.engine.play_entry(ids[0], 0).await.unwrap();
    let StreamLocation::Proxied { url, .. } = s.location().await else {
        panic!("streams go through the cache")
    };
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let whole = client.get(url).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(whole.len(), BEST);

    s.engine.set_data_saver(DataSaverMode::Always).unwrap();
    s.engine.play_entry(ids[0], 0).await.unwrap();
    let StreamLocation::File { path } = s.location().await else {
        panic!("should play from the cache")
    };
    assert_eq!(std::fs::metadata(&path).unwrap().len(), BEST as u64);
    assert_eq!(s.streams.asked_for("a").len(), 1);
}

#[tokio::test]
async fn saves_can_wait_for_wifi_and_stay_best_quality() {
    let s = setup().await;
    s.engine.remember(&[track("a")]);
    s.engine.set_data_saver(DataSaverMode::Always).unwrap();
    s.engine.set_on_mobile_data(true);
    assert!(s.engine.may_save_now().is_ok(), "a separate choice");
    let path = s.engine.save(&track("a").id).await.unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), BEST as u64);

    s.engine.set_wifi_only_saves(true).unwrap();
    assert_eq!(s.engine.may_save_now(), Err(Error::NeedsWifi));
    s.engine.remember(&[track("b")]);
    assert_eq!(s.engine.save(&track("a").id).await.unwrap(), path);
    assert_eq!(s.engine.save(&track("b").id).await, Err(Error::NeedsWifi));
    assert!(s.streams.asked_for("b").is_empty());
    s.engine.set_on_mobile_data(false);
    assert!(s.engine.may_save_now().is_ok());
}

#[tokio::test]
async fn metered_handoff_stops_before_the_next_chunk_and_allows_retry() {
    let state = Arc::new(Mutex::new((None::<Engine>, 0)));
    let request = state.clone();
    let s = setup_with_hook(move || {
        let mut guard = request.lock().unwrap();
        guard.1 += 1;
        if let Some(engine) = guard.0.take() {
            engine.set_on_mobile_data(true);
        }
    })
    .await;
    s.engine.remember(&[track("a")]);
    s.engine.set_wifi_only_saves(true).unwrap();
    state.lock().unwrap().0 = Some(s.engine.clone());
    assert_eq!(s.engine.save(&track("a").id).await, Err(Error::NeedsWifi));
    assert_eq!(state.lock().unwrap().1, 1);
    assert!(s.engine.saved_tracks().is_empty());
    s.engine.set_on_mobile_data(false);
    let path = s.engine.save(&track("a").id).await.unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), BEST as u64);
}
