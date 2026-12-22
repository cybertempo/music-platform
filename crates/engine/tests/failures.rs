//! A song never fails silently: lookups that often clear on their own are retried
//! once, player errors are retried once, and anything left ends in `Error` with a
//! `PlaybackFailed` the UI can show.
#![allow(clippy::unwrap_used)]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, PlayerCommands, Registry};

/// `blocked1-*` is bot-checked on the first lookup only, `blocked-*` always;
/// anything else resolves.
#[derive(Default)]
struct FlakyResolver {
    calls: Mutex<HashMap<String, u32>>,
}

impl FlakyResolver {
    fn calls(&self, local: &str) -> u32 {
        self.calls.lock().unwrap().get(local).copied().unwrap_or(0)
    }
}

#[async_trait]
impl StreamResolver for FlakyResolver {
    fn id(&self) -> &str {
        "flaky"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        let n = {
            let mut c = self.calls.lock().unwrap();
            let n = c.entry(t.local().to_owned()).or_default();
            *n += 1;
            *n
        };
        let blocked =
            (t.local().starts_with("blocked1") && n == 1) || t.local().starts_with("blocked-");
        if blocked {
            return Err(Error::BlockedByProvider {
                retry_after_ms: None,
            });
        }
        Ok(ResolvedStream {
            url: format!("https://example.invalid/{}", t.local()),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: None,
            expires_at_unix_ms: None,
            fetch: FetchStrategy::Whole,
            loudness_db: None,
            resolved_by: "flaky".into(),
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

fn setup() -> (Engine, PlayerCommands, Arc<FlakyResolver>) {
    let r = Arc::new(FlakyResolver::default());
    let reg = Registry::new().with_resolver(r.clone()).unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: fresh_data_dir(),
        cache_dir: "/tmp/failures-c".into(),
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    };
    let (e, c) = Engine::new(env, reg);
    (e, c, r)
}

/// Loads sent so far, preload traffic skipped.
fn loads(cmds: &mut PlayerCommands) -> Vec<QueueEntryId> {
    let mut out = vec![];
    while let Ok(c) = cmds.0.try_recv() {
        if let PlayerCommand::Load { entry, .. } = c {
            out.push(entry);
        }
    }
    out
}

/// The errors of every `PlaybackFailed` emitted within a short wait.
async fn failures(events: &mut music_engine::bus::Subscription) -> Vec<Error> {
    let mut out = vec![];
    while let Ok(music_engine::bus::Received::Event(e)) =
        tokio::time::timeout(Duration::from_millis(100), events.recv()).await
    {
        if let EngineEvent::PlaybackFailed { error, .. } = e.event {
            out.push(error);
        }
    }
    out
}

#[tokio::test(start_paused = true)]
async fn a_bot_check_that_clears_is_retried_once_and_plays() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("blocked1-a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(r.calls("blocked1-a"), 2);
    assert_eq!(loads(&mut cmds), [ids[0]]);
    assert_ne!(engine.playback_state(), PlaybackState::Error);
}

#[tokio::test(start_paused = true)]
async fn a_lasting_bot_check_is_tried_twice_then_reported() {
    let (engine, mut cmds, r) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("blocked-a")]);
    let err = engine.play_entry(ids[0], 0).await.unwrap_err();
    assert!(matches!(err, Error::BlockedByProvider { .. }));
    assert_eq!(r.calls("blocked-a"), 2, "one automatic retry, no more");
    assert!(loads(&mut cmds).is_empty());
    assert_eq!(engine.playback_state(), PlaybackState::Error);
    let f = failures(&mut events).await;
    assert!(matches!(f.as_slice(), [Error::BlockedByProvider { .. }]));
}

#[tokio::test(start_paused = true)]
async fn a_skip_during_the_retry_wait_drops_the_retry() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("blocked-a"), track("b")]);
    let slow = {
        let e = engine.clone();
        let a = ids[0];
        tokio::spawn(async move { e.play_entry(a, 0).await })
    };
    // Let the first lookup fail and the retry wait start, then skip.
    tokio::time::sleep(Duration::from_millis(100)).await;
    engine.next().await.unwrap();
    slow.await.unwrap().unwrap();
    assert_eq!(
        r.calls("blocked-a"),
        1,
        "no second lookup for a skipped song"
    );
    assert_eq!(loads(&mut cmds), [ids[1]]);
}

#[tokio::test]
async fn a_player_network_error_retries_once_then_reports() {
    let (engine, mut cmds, r) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let net = || PlayerEvent::Error {
        entry: Some(ids[0]),
        kind: PlayerErrorKind::Network,
        message: "connection reset".into(),
    };
    engine.on_player_event(net()).await.unwrap();
    assert_eq!(r.calls("a"), 2, "looked up again");
    assert_eq!(loads(&mut cmds), [ids[0], ids[0]], "and reloaded");

    engine.on_player_event(net()).await.unwrap();
    assert_eq!(engine.playback_state(), PlaybackState::Error);
    let f = failures(&mut events).await;
    assert!(matches!(f.as_slice(), [Error::Network { .. }]));
}

#[tokio::test]
async fn an_undecodable_file_fails_straight_away() {
    let (engine, _cmds, r) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    engine
        .on_player_event(PlayerEvent::Error {
            entry: Some(ids[0]),
            kind: PlayerErrorKind::Decode,
            message: "invalid data".into(),
        })
        .await
        .unwrap();
    assert_eq!(r.calls("a"), 1, "no pointless retry");
    assert_eq!(engine.playback_state(), PlaybackState::Error);
    let f = failures(&mut events).await;
    assert!(matches!(f.as_slice(), [Error::Unavailable { .. }]));
}

/// Each engine gets its own library, so a queue saved by one test is never
/// restored into another.
fn fresh_data_dir() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "engine-test-{}-{}-{n}",
        env!("CARGO_CRATE_NAME"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
