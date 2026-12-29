//! Playback and Save through the shared cache and the local proxy, end to end:
//! resolver → cache → proxy → "player" (an HTTP client), against a local origin.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use music_core::*;
use music_engine::{Engine, Registry};

const CHUNK: u64 = 1024;

fn audio() -> Vec<u8> {
    (0..10_500u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect()
}

struct Origin {
    data: Vec<u8>,
    requests: AtomicUsize,
    forbid_next: AtomicUsize,
    query_mode: bool,
}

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

async fn serve(
    State(o): State<Arc<Origin>>,
    axum::extract::RawQuery(q): axum::extract::RawQuery,
    headers: HeaderMap,
) -> Response {
    o.requests.fetch_add(1, Ordering::SeqCst);
    if take_one(&o.forbid_next) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let spec = if o.query_mode {
        q.and_then(|q| {
            q.split('&')
                .find_map(|kv| kv.strip_prefix("range=").map(str::to_owned))
        })
    } else {
        headers
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .map(str::to_owned)
    };
    let Some((a, b)) = spec.as_deref().and_then(|s| s.split_once('-')) else {
        return o.data.clone().into_response();
    };
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let b = b.min(o.data.len() - 1);
    let body = o.data[a..=b].to_vec();
    if o.query_mode {
        body.into_response()
    } else {
        (
            StatusCode::PARTIAL_CONTENT,
            [(
                header::CONTENT_RANGE,
                format!("bytes {a}-{b}/{}", o.data.len()),
            )],
            body,
        )
            .into_response()
    }
}

async fn start_origin(query_mode: bool) -> (String, Arc<Origin>) {
    let origin = Arc::new(Origin {
        data: audio(),
        requests: AtomicUsize::new(0),
        forbid_next: AtomicUsize::new(0),
        query_mode,
    });
    let app = Router::new()
        .route("/audio", get(serve))
        .with_state(origin.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/audio?sig=secret"), origin)
}

struct LocalResolver {
    url: String,
    len: u64,
    query_mode: bool,
    resolves: AtomicUsize,
}

#[async_trait]
impl StreamResolver for LocalResolver {
    fn id(&self) -> &str {
        "local-test"
    }
    fn handles(&self, t: &TrackId) -> bool {
        t.source().as_str() == "fake"
    }
    async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        self.resolves.fetch_add(1, Ordering::SeqCst);
        Ok(ResolvedStream {
            url: self.url.clone(),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: Some(self.len),
            expires_at_unix_ms: None,
            fetch: if self.query_mode {
                FetchStrategy::RangeQuery { chunk_bytes: CHUNK }
            } else {
                FetchStrategy::RangeHeader { chunk_bytes: CHUNK }
            },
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

async fn player_get(url: &str, range: &str) -> (u16, Vec<u8>) {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let r = client.get(url).header("Range", range).send().await.unwrap();
    (r.status().as_u16(), r.bytes().await.unwrap().to_vec())
}

async fn setup(
    query_mode: bool,
) -> (
    tempfile::TempDir,
    Engine,
    music_engine::PlayerCommands,
    Arc<Origin>,
    Arc<LocalResolver>,
) {
    let dir = tempfile::tempdir().unwrap();
    let (url, origin) = start_origin(query_mode).await;
    let resolver = Arc::new(LocalResolver {
        url,
        len: origin.data.len() as u64,
        query_mode,
        resolves: AtomicUsize::new(0),
    });
    let reg = Registry::new().with_resolver(resolver.clone()).unwrap();
    let (engine, cmds) = Engine::new(env(dir.path()), reg);
    (dir, engine, cmds, origin, resolver)
}

/// The next Load or Stop, skipping gapless preload traffic and the Pause that
/// silences the old song when another is chosen.
async fn next_load(cmds: &mut music_engine::PlayerCommands) -> PlayerCommand {
    loop {
        match cmds.0.recv().await.unwrap() {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload | PlayerCommand::Pause => {
                continue;
            }
            other => return other,
        }
    }
}

fn proxied(cmd: PlayerCommand) -> String {
    match cmd {
        PlayerCommand::Load {
            location: StreamLocation::Proxied { url, .. },
            ..
        } => url,
        other => panic!("expected a proxied Load, got {other:?}"),
    }
}

#[tokio::test]
async fn play_seek_and_save_share_one_transfer() {
    let (_dir, engine, mut cmds, origin, _resolver) = setup(false).await;
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let url = proxied(cmds.0.recv().await.unwrap());
    assert!(
        url.starts_with("http://127.0.0.1:"),
        "player gets a local handle"
    );
    assert!(
        !url.contains("sig=secret"),
        "the stream URL never reaches the player"
    );

    // The player seeks into the middle first.
    let (status, body) = player_get(&url, "bytes=6000-6999").await;
    assert_eq!(status, 206);
    assert_eq!(body, origin.data[6000..7000]);
    assert_eq!(
        origin.requests.load(Ordering::SeqCst),
        2,
        "only the chunks the seek needs"
    );

    // Save fills the gaps and reuses what playback fetched.
    engine.remember(&[track("a")]);
    let path = engine.save(&track("a").id).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), origin.data);
    let chunks = origin.data.len().div_ceil(CHUNK as usize);
    assert_eq!(
        origin.requests.load(Ordering::SeqCst),
        chunks,
        "no chunk fetched twice"
    );
    assert_eq!(path.extension().unwrap(), "webm");
}

#[tokio::test]
async fn an_expired_link_is_refreshed_through_the_resolvers() {
    let (_dir, engine, mut cmds, origin, resolver) = setup(false).await;
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let url = proxied(cmds.0.recv().await.unwrap());
    assert_eq!(resolver.resolves.load(Ordering::SeqCst), 1);

    origin.forbid_next.store(1, Ordering::SeqCst);
    let (status, body) = player_get(&url, "bytes=0-99").await;
    assert_eq!(status, 206);
    assert_eq!(body, origin.data[..100]);
    assert_eq!(
        resolver.resolves.load(Ordering::SeqCst),
        2,
        "refreshed once"
    );
}

#[tokio::test]
async fn youtube_style_range_query_works() {
    let (_dir, engine, _cmds, origin, _r) = setup(true).await;
    engine.remember(&[track("q")]);
    let path = engine.save(&track("q").id).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), origin.data);
}

#[tokio::test]
async fn the_previous_handle_is_revoked_when_the_track_changes() {
    let (_dir, engine, mut cmds, _origin, _r) = setup(false).await;
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let first = proxied(next_load(&mut cmds).await);
    engine.play_entry(ids[1], 0).await.unwrap();
    let second = proxied(next_load(&mut cmds).await);
    assert_ne!(first, second);
    assert_eq!(player_get(&first, "bytes=0-9").await.0, 404);
    assert_eq!(player_get(&second, "bytes=0-9").await.0, 206);
}

fn cached_ids(dir: &std::path::Path) -> std::collections::BTreeSet<String> {
    std::fs::read_dir(dir.join("cache/streams"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.split_once('.').map(|(id, _)| id.to_owned())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn clearing_the_cache_keeps_only_the_playing_song() {
    let (dir, engine, mut cmds, _origin, _r) = setup(false).await;
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let a = proxied(next_load(&mut cmds).await);
    assert_eq!(player_get(&a, "bytes=0-9").await.0, 206);
    engine.play_entry(ids[1], 0).await.unwrap();
    let b = proxied(next_load(&mut cmds).await);
    assert_eq!(player_get(&b, "bytes=0-9").await.0, 206);
    assert_eq!(cached_ids(dir.path()).len(), 2);

    engine.clear_cache().await.unwrap();
    assert_eq!(cached_ids(dir.path()).len(), 1, "the playing song stays");
    assert_eq!(
        player_get(&b, "bytes=100-109").await.0,
        206,
        "and still plays"
    );
}

#[test]
fn the_cache_limit_is_kept_after_a_restart() {
    // Each run has its own runtime: dropping it ends everything the run left going, as
    // closing the app does.
    let run = || tokio::runtime::Runtime::new().unwrap();
    let dir = run().block_on(async {
        let (dir, engine, mut cmds, _origin, _r) = setup(false).await;
        let ids = engine.enqueue(vec![track("a")]);
        engine.play_entry(ids[0], 0).await.unwrap();
        let a = proxied(next_load(&mut cmds).await);
        assert_eq!(player_get(&a, "bytes=0-9").await.0, 206);
        engine.set_cache_limit(0).unwrap();
        dir
    });
    assert_eq!(
        cached_ids(dir.path()).len(),
        1,
        "it was playing until the end"
    );

    // The next start trims what the last run left behind.
    run().block_on(async {
        let (_engine, _cmds) = Engine::new(env(dir.path()), Registry::new());
        for _ in 0..50 {
            if cached_ids(dir.path()).is_empty() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("cache not trimmed: {:?}", cached_ids(dir.path()));
    });
}

#[tokio::test]
async fn reaching_a_preloaded_song_does_not_look_it_up_again() {
    // Audit M6: the player can't take the gapless handoff yet, so the engine loads
    // the next song when the current one ends. It must reuse the stream the preload
    // already looked up instead of asking the extractor a second time.
    let (_dir, engine, mut cmds, _origin, resolver) = setup(false).await;
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    loop {
        if let PlayerCommand::Preload { entry, .. } = cmds.0.recv().await.unwrap() {
            assert_eq!(entry, ids[1]);
            break;
        }
    }
    assert_eq!(resolver.resolves.load(Ordering::SeqCst), 2);

    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    let url = loop {
        match next_load(&mut cmds).await {
            PlayerCommand::Load {
                entry,
                location: StreamLocation::Proxied { url, .. },
                ..
            } if entry == ids[1] => break url,
            _ => continue,
        }
    };
    assert_eq!(player_get(&url, "bytes=0-9").await.0, 206);
    assert_eq!(
        resolver.resolves.load(Ordering::SeqCst),
        2,
        "no second lookup for the preloaded song"
    );
}

/// The player can't read a file although every byte arrived and was kept as sent. What was
/// kept is thrown away and fetched again, once.
#[tokio::test]
async fn a_kept_file_the_player_cannot_read_is_fetched_again_once() {
    let (url, origin) = start_origin(false).await;
    let resolver = Arc::new(LocalResolver {
        url,
        len: origin.data.len() as u64,
        query_mode: false,
        resolves: AtomicUsize::new(0),
    });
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
    let (engine, mut cmds) = Engine::new(env, Registry::new().with_resolver(resolver).unwrap());
    let entry = engine.enqueue(vec![track("a")])[0];
    engine.play_entry(entry, 0).await.unwrap();

    let mut plays = async || {
        loop {
            if let Some(PlayerCommand::Load { location, .. }) = cmds.0.recv().await {
                let StreamLocation::Proxied { url, .. } = location else {
                    panic!("not cached")
                };
                let body = reqwest::get(url).await.unwrap().bytes().await.unwrap();
                assert_eq!(body, origin.data);
                return origin.requests.load(Ordering::SeqCst);
            }
        }
    };
    let unreadable = || PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Decode,
        message: "Failed to recognize file format.".into(),
    };
    let first = plays().await;
    engine.on_player_event(unreadable()).await.unwrap();
    assert!(plays().await >= first + 11, "every chunk again");
    engine.on_player_event(unreadable()).await.unwrap();
    assert_eq!(engine.playback_state(), PlaybackState::Error);
}
