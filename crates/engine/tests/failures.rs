//! A song never fails silently: lookups that often clear on their own are retried
//! once, player errors a few times, and anything left ends in `Error` with a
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
    setup_in(fresh_data_dir())
}

fn setup_in(data_dir: std::path::PathBuf) -> (Engine, PlayerCommands, Arc<FlakyResolver>) {
    let r = Arc::new(FlakyResolver::default());
    let reg = Registry::new().with_resolver(r.clone()).unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir,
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

fn broken(entry: QueueEntryId, message: &str) -> PlayerEvent {
    PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Network,
        message: message.into(),
    }
}

fn at(entry: QueueEntryId, position_ms: u64) -> PlayerEvent {
    PlayerEvent::Position {
        entry,
        position_ms,
        sampled_at_unix_ms: 0,
    }
}

/// Where each Load sent so far starts.
fn starts(cmds: &mut PlayerCommands) -> Vec<u64> {
    let mut out = vec![];
    while let Ok(c) = cmds.0.try_recv() {
        if let PlayerCommand::Load { start_ms, .. } = c {
            out.push(start_ms);
        }
    }
    out
}

/// Seen with a real mpv: one refused connection logs two errors.
#[tokio::test(start_paused = true)]
async fn several_errors_about_one_failure_are_one_failure() {
    let (engine, mut cmds, _) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    engine.on_player_event(at(ids[0], 83_000)).await.unwrap();
    starts(&mut cmds);

    let (one, two) = tokio::join!(
        engine.on_player_event(broken(ids[0], "tcp: Connection failed")),
        engine.on_player_event(broken(ids[0], "Failed to open")),
    );
    one.unwrap();
    two.unwrap();
    assert_eq!(starts(&mut cmds), [83_000], "loaded once, where it stopped");
    assert_ne!(engine.playback_state(), PlaybackState::Error);
    assert!(failures(&mut events).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_lasting_player_error_is_reported_and_play_goes_on_from_there() {
    let (engine, mut cmds, _) = setup();
    let mut events = engine.subscribe();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    engine.on_player_event(at(ids[0], 83_000)).await.unwrap();
    starts(&mut cmds);

    let tries = music_engine::trouble::RECOVERY_DELAYS.len();
    for _ in 0..tries {
        engine.on_player_event(broken(ids[0], "x")).await.unwrap();
        assert_ne!(engine.playback_state(), PlaybackState::Error);
    }
    assert_eq!(starts(&mut cmds), vec![83_000; tries]);
    engine.on_player_event(broken(ids[0], "x")).await.unwrap();
    // The failed player winding down must not hide the error.
    let paused = PlayerEvent::State {
        entry: Some(ids[0]),
        state: PlaybackState::Paused,
    };
    engine.on_player_event(paused).await.unwrap();
    assert_eq!(engine.playback_state(), PlaybackState::Error);
    let f = failures(&mut events).await;
    assert!(matches!(f.as_slice(), [Error::Network { .. }]));

    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(
        starts(&mut cmds),
        [83_000],
        "the retry button keeps the place"
    );
}

#[tokio::test(start_paused = true)]
async fn trouble_that_passed_does_not_count_against_the_next() {
    let (engine, mut cmds, _) = setup();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    for i in 1..=10 {
        engine
            .on_player_event(at(ids[0], i * 15_000))
            .await
            .unwrap();
        engine.on_player_event(broken(ids[0], "x")).await.unwrap();
        assert_ne!(engine.playback_state(), PlaybackState::Error, "time {i}");
    }
    assert_eq!(starts(&mut cmds).last(), Some(&150_000));
}

#[tokio::test(start_paused = true)]
async fn a_file_shorter_than_it_says_still_ends() {
    let (engine, mut cmds, _) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let length = PlayerEvent::Duration {
        entry: ids[0],
        duration_ms: 240_000,
    };
    engine.on_player_event(length).await.unwrap();
    engine.on_player_event(at(ids[0], 180_000)).await.unwrap();
    loads(&mut cmds);
    let ended = || PlayerEvent::Ended { entry: ids[0] };
    engine.on_player_event(ended()).await.unwrap();
    engine.on_player_event(ended()).await.unwrap();
    assert_eq!(loads(&mut cmds), ids, "tried once more, then moved on");
}

#[tokio::test(start_paused = true)]
async fn problems_are_noted_without_saying_which_song() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _cmds, _) = setup_in(dir.path().into());
    let ids = engine.enqueue(vec![track("dQw4w9WgXcQ")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    engine.on_player_event(at(ids[0], 83_000)).await.unwrap();
    let message = "Failed to open http://127.0.0.1:4000/dQw4w9WgXcQ?key=secret [mobile data]";
    engine
        .on_player_event(broken(ids[0], message))
        .await
        .unwrap();

    let noted = std::fs::read_to_string(dir.path().join("crash/playback.txt")).unwrap();
    let (_, what) = noted.trim_end().split_once(' ').unwrap();
    assert_eq!(what, "Network at 1:23: Failed to open <link> [mobile data]");
}

/// Seen with a real mpv: a stream cut off for good is reported as the song's end.
#[tokio::test(start_paused = true)]
async fn a_stream_cut_off_early_is_not_the_end_of_the_song() {
    let (engine, mut cmds, _) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    let length = PlayerEvent::Duration {
        entry: ids[0],
        duration_ms: 240_000,
    };
    engine.on_player_event(length).await.unwrap();
    engine.on_player_event(at(ids[0], 60_000)).await.unwrap();
    starts(&mut cmds);
    let ended = || PlayerEvent::Ended { entry: ids[0] };
    engine.on_player_event(ended()).await.unwrap();
    assert_eq!(starts(&mut cmds), [60_000], "the same song goes on");

    engine.on_player_event(at(ids[0], 239_500)).await.unwrap();
    engine.on_player_event(ended()).await.unwrap();
    assert_eq!(loads(&mut cmds), [ids[1]], "a real end moves on");
}

#[tokio::test(start_paused = true)]
async fn the_listener_stays_in_charge_while_a_song_recovers() {
    let (engine, mut cmds, _) = setup();
    let ids = engine.enqueue(vec![track("a"), track("b")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    engine.on_player_event(at(ids[0], 60_000)).await.unwrap();
    while cmds.0.try_recv().is_ok() {}

    // Moving the slider and pausing hold.
    let entry = ids[0];
    let recovering =
        |e: Engine| tokio::spawn(async move { e.on_player_event(broken(entry, "x")).await });
    let slow = recovering(engine.clone());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(engine.playback_state(), PlaybackState::Buffering);
    engine.seek(90_000);
    engine.pause();
    slow.await.unwrap().unwrap();
    let mut load = None;
    while let Ok(c) = cmds.0.try_recv() {
        if let PlayerCommand::Load {
            start_ms, autoplay, ..
        } = c
        {
            load = Some((start_ms, autoplay));
        }
    }
    assert_eq!(load, Some((90_000, false)));

    // So does a skip.
    let slow = recovering(engine.clone());
    tokio::time::sleep(Duration::from_millis(50)).await;
    engine.next().await.unwrap();
    slow.await.unwrap().unwrap();
    assert_eq!(loads(&mut cmds), [ids[1]]);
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
