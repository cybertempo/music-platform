//! Playback transitions from the engineering audit: E1 (a slow earlier selection must
//! not replace the latest), E2 (a failed resolve must not stay Loading) and E3
//! (removing the playing entry must change what plays). Resolves are held by explicit
//! gates, not timers, so the interleavings are deterministic.
#![allow(clippy::unwrap_used)]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, PlayerCommands, Registry, RepeatMode};
use tokio::sync::watch;

/// Resolves instantly unless a gate is held for the track; then every resolve of it
/// (playback or a background preload) waits until the gate opens. Tracks named
/// `bad*` fail with `unavailable`.
#[derive(Default)]
struct GatedResolver {
    gates: Mutex<HashMap<String, watch::Receiver<bool>>>,
}

struct Gate(watch::Sender<bool>);

impl Gate {
    fn notify_one(&self) {
        let _ = self.0.send(true);
    }
}

impl GatedResolver {
    fn hold(&self, local: &str) -> Gate {
        let (tx, rx) = watch::channel(false);
        self.gates.lock().unwrap().insert(local.into(), rx);
        Gate(tx)
    }
}

#[async_trait]
impl StreamResolver for GatedResolver {
    fn id(&self) -> &str {
        "gated"
    }
    fn handles(&self, t: &TrackId) -> bool {
        t.source().as_str() == "fake"
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        let gate = self.gates.lock().unwrap().get(t.local()).cloned();
        if let Some(mut g) = gate {
            let _ = g.wait_for(|open| *open).await;
        }
        if t.local().starts_with("bad") {
            return Err(Error::Unavailable {
                reason: UnavailableReason::Removed,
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
            resolved_by: "gated".into(),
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

fn env() -> HostEnv {
    HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: fresh_data_dir(),
        cache_dir: "/tmp/transitions-c".into(),
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    }
}

fn setup() -> (Engine, PlayerCommands, Arc<GatedResolver>) {
    let r = Arc::new(GatedResolver::default());
    let reg = Registry::new().with_resolver(r.clone()).unwrap();
    let (e, c) = Engine::new(env(), reg);
    (e, c, r)
}

/// Every Load and Stop sent so far (preload traffic skipped), after letting spawned
/// work settle.
async fn drain(cmds: &mut PlayerCommands) -> Vec<PlayerCommand> {
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut out = vec![];
    while let Ok(c) = cmds.0.try_recv() {
        if !matches!(
            c,
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload
        ) {
            out.push(c);
        }
    }
    out
}

fn loads(cmds: &[PlayerCommand]) -> Vec<QueueEntryId> {
    cmds.iter()
        .filter_map(|c| match c {
            PlayerCommand::Load { entry, .. } => Some(*entry),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn e1_slow_earlier_selection_never_replaces_the_latest() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    let gate_a = r.hold("a");

    let slow = {
        let e = engine.clone();
        let a = ids[0];
        tokio::spawn(async move { e.play_entry(a, 0).await })
    };
    tokio::task::yield_now().await;
    engine.play_entry(ids[1], 0).await.unwrap();
    gate_a.notify_one();
    slow.await.unwrap().unwrap();

    let sent = drain(&mut cmds).await;
    assert_eq!(loads(&sent), [ids[1]], "only B reaches the player");
    assert_eq!(engine.queue_snapshot().current, Some(ids[1]));
}

#[tokio::test]
async fn e1_stop_during_a_slow_resolve_stays_stopped() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("a")]);
    let gate = r.hold("a");
    let slow = {
        let e = engine.clone();
        let a = ids[0];
        tokio::spawn(async move { e.play_entry(a, 0).await })
    };
    tokio::task::yield_now().await;
    // Removing the only entry stops playback.
    engine.edit_queue(|q| q.remove(None, ids[0])).unwrap();
    gate.notify_one();
    slow.await.unwrap().unwrap();
    let sent = drain(&mut cmds).await;
    assert!(loads(&sent).is_empty(), "{sent:?}");
    assert!(sent.contains(&PlayerCommand::Stop));
    assert_eq!(engine.playback_state(), PlaybackState::Idle);
}

#[tokio::test]
async fn e1_a_then_b_then_a_plays_a() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    let gate_b = r.hold("b");
    engine.play_entry(ids[0], 0).await.unwrap();
    let slow_b = {
        let e = engine.clone();
        let b = ids[1];
        tokio::spawn(async move { e.play_entry(b, 0).await })
    };
    tokio::task::yield_now().await;
    engine.play_entry(ids[0], 0).await.unwrap();
    gate_b.notify_one();
    slow_b.await.unwrap().unwrap();
    let sent = drain(&mut cmds).await;
    assert_eq!(loads(&sent), [ids[0], ids[0]]);
    assert_eq!(engine.queue_snapshot().current, Some(ids[0]));
}

#[tokio::test]
async fn e1_expired_link_retry_during_a_skip_is_dropped() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    drain(&mut cmds).await;

    // A's link expires; its re-resolve is slow, and the listener skips meanwhile.
    let gate = r.hold("a");
    let retry = {
        let e = engine.clone();
        let a = ids[0];
        tokio::spawn(async move {
            e.on_player_event(PlayerEvent::Error {
                entry: Some(a),
                kind: PlayerErrorKind::Forbidden,
                message: "403".into(),
            })
            .await
        })
    };
    tokio::task::yield_now().await;
    engine.next().await.unwrap();
    gate.notify_one();
    retry.await.unwrap().unwrap();
    let sent = drain(&mut cmds).await;
    assert_eq!(loads(&sent), [ids[1]], "the stale retry never reloads A");
}

#[tokio::test]
async fn e2_failed_resolve_ends_in_error_not_loading() {
    let (engine, _cmds, _r) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("bad")]);
    let err = engine.play_entry(ids[0], 0).await.unwrap_err();
    assert!(matches!(err, Error::Unavailable { .. }));
    assert_eq!(engine.playback_state(), PlaybackState::Error);
    let mut failed = false;
    while let Ok(music_engine::bus::Received::Event(e)) =
        tokio::time::timeout(Duration::from_millis(100), events.recv()).await
    {
        if let EngineEvent::PlaybackFailed { error, .. } = e.event {
            failed = matches!(error, Error::Unavailable { .. });
        }
    }
    assert!(failed, "the reason reaches the UI");
}

#[tokio::test]
async fn e2_no_resolver_also_ends_in_error() {
    let (engine, _cmds) = Engine::new(env(), Registry::new());
    let ids = engine.enqueue(vec![track("a")]);
    assert!(engine.play_entry(ids[0], 0).await.is_err());
    assert_eq!(engine.playback_state(), PlaybackState::Error);
}

#[tokio::test]
async fn e2_an_obsolete_failure_leaves_the_newer_track_alone() {
    let (engine, mut cmds, r) = setup();
    let ids = engine.enqueue(vec![track("bad"), track("b")]);
    let gate = r.hold("bad");
    let slow = {
        let e = engine.clone();
        let a = ids[0];
        tokio::spawn(async move { e.play_entry(a, 0).await })
    };
    tokio::task::yield_now().await;
    engine.play_entry(ids[1], 0).await.unwrap();
    gate.notify_one();
    slow.await.unwrap().unwrap(); // superseded: not an error for anyone
    assert_eq!(engine.playback_state(), PlaybackState::Loading);
    assert_eq!(loads(&drain(&mut cmds).await), [ids[1]]);
}

#[tokio::test]
async fn e3_removing_the_playing_entry_plays_the_next() {
    let (engine, mut cmds, _r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b"), track("c")]);
    engine.play_entry(ids[1], 0).await.unwrap();
    drain(&mut cmds).await;
    engine.edit_queue(|q| q.remove(None, ids[1])).unwrap();
    assert_eq!(loads(&drain(&mut cmds).await), [ids[2]]);
    assert_eq!(engine.queue_snapshot().current, Some(ids[2]));
}

#[tokio::test]
async fn e3_removing_the_last_playing_entry_stops_instead_of_jumping_back() {
    let (engine, mut cmds, _r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[1], 0).await.unwrap();
    drain(&mut cmds).await;
    engine.edit_queue(|q| q.remove(None, ids[1])).unwrap();
    assert_eq!(drain(&mut cmds).await, [PlayerCommand::Stop]);
    assert_eq!(engine.queue_snapshot().current, None);
}

#[tokio::test]
async fn e3_removing_the_last_entry_on_repeat_all_wraps() {
    let (engine, mut cmds, _r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine
        .edit_queue(|q| q.set_repeat(None, RepeatMode::All))
        .unwrap();
    engine.play_entry(ids[1], 0).await.unwrap();
    drain(&mut cmds).await;
    engine.edit_queue(|q| q.remove(None, ids[1])).unwrap();
    assert_eq!(loads(&drain(&mut cmds).await), [ids[0]]);
}

#[tokio::test]
async fn e3_editing_other_entries_never_restarts_playback() {
    let (engine, mut cmds, _r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b"), track("c")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    drain(&mut cmds).await;
    engine.edit_queue(|q| q.remove(None, ids[2])).unwrap();
    engine
        .edit_queue(|q| q.move_entry(None, ids[1], 0))
        .unwrap();
    engine.edit_queue(|q| q.pin(None, ids[1], true)).unwrap();
    assert!(drain(&mut cmds).await.is_empty());
}

#[tokio::test]
async fn e3_removal_while_idle_does_not_start_playback() {
    let (engine, mut cmds, _r) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.edit_queue(|q| q.remove(None, ids[0])).unwrap();
    assert!(drain(&mut cmds).await.is_empty());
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
