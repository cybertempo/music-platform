//! A song that broke is tried again after a wait. Whatever happens during that wait, or
//! while the song is looked up again, comes first: an old try must never touch music that
//! plays again, nor bring back something the listener left.
#![allow(clippy::unwrap_used)]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::bus::Received;
use music_engine::{Engine, PlayerCommands, Registry, Subscription};

/// Takes `delay` for each lookup, and fails while `offline`.
#[derive(Default)]
struct SlowResolver {
    delay: Mutex<Duration>,
    offline: Mutex<bool>,
}

#[async_trait]
impl StreamResolver for SlowResolver {
    fn id(&self) -> &str {
        "slow"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        let delay = *self.delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        if *self.offline.lock().unwrap() {
            return Err(Error::Offline);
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
            resolved_by: "slow".into(),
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

/// Two songs queued. The first one played to 1:00.
struct Rig {
    engine: Engine,
    cmds: PlayerCommands,
    events: Subscription,
    resolver: Arc<SlowResolver>,
    ids: Vec<QueueEntryId>,
    data_dir: PathBuf,
}

const MINUTE: u64 = 60_000;

fn engine_in(data_dir: PathBuf, r: Arc<SlowResolver>) -> (Engine, PlayerCommands) {
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        cache_dir: data_dir.join("cache"),
        data_dir,
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    };
    Engine::new(env, Registry::new().with_resolver(r).unwrap())
}

impl Rig {
    async fn new() -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let data_dir =
            std::env::temp_dir().join(format!("engine-recovery-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).unwrap();
        let resolver = Arc::new(SlowResolver::default());
        let (engine, cmds) = engine_in(data_dir.clone(), resolver.clone());
        let events = engine.subscribe();
        let ids = engine.enqueue(vec![track("a"), track("b")]);
        engine.play_entry(ids[0], 0).await.unwrap();
        let mut rig = Self {
            engine,
            cmds,
            events,
            resolver,
            ids,
            data_dir,
        };
        rig.say(rig.state(PlaybackState::Playing)).await;
        rig.at(MINUTE).await;
        rig.sent();
        rig
    }

    fn state(&self, state: PlaybackState) -> PlayerEvent {
        PlayerEvent::State {
            entry: Some(self.ids[0]),
            state,
        }
    }

    async fn say(&self, e: PlayerEvent) {
        self.engine.on_player_event(e).await.unwrap();
    }

    async fn at(&self, position_ms: u64) {
        self.say(PlayerEvent::Position {
            entry: self.ids[0],
            position_ms,
            sampled_at_unix_ms: 0,
        })
        .await;
    }

    /// The music plays from `from` for `seconds`, as the player reports it.
    async fn plays(&self, from: u64, seconds: u64) {
        for s in 1..=seconds {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.at(from + s * 1000).await;
        }
    }

    /// The stream breaks. Doesn't wait for the engine to get over it.
    async fn breaks(&self) {
        let (engine, entry) = (self.engine.clone(), self.ids[0]);
        tokio::spawn(async move {
            engine
                .on_player_event(PlayerEvent::Error {
                    entry: Some(entry),
                    kind: PlayerErrorKind::Network,
                    message: "tcp: Connection failed".into(),
                })
                .await
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    /// Every lookup from now on takes a while.
    fn slow_lookups(&self) {
        *self.resolver.delay.lock().unwrap() = Duration::from_secs(3);
    }

    /// Longer than all tries together.
    async fn long_after(&self) {
        tokio::time::sleep(Duration::from_secs(120)).await;
    }

    fn sent(&mut self) -> Vec<PlayerCommand> {
        std::iter::from_fn(|| self.cmds.0.try_recv().ok()).collect()
    }

    /// Presses Play. That loads on the engine's own threads, where this test's clock
    /// doesn't count, so this waits for real.
    fn play(&mut self) -> Vec<(QueueEntryId, u64)> {
        *self.resolver.delay.lock().unwrap() = Duration::ZERO;
        self.engine.resume();
        for _ in 0..1_000 {
            let loads = self.loads();
            if !loads.is_empty() {
                return loads;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        vec![]
    }

    /// The songs handed to the player since the last look, and from where.
    fn loads(&mut self) -> Vec<(QueueEntryId, u64)> {
        self.sent()
            .into_iter()
            .filter_map(|c| match c {
                PlayerCommand::Load {
                    entry, start_ms, ..
                } => Some((entry, start_ms)),
                _ => None,
            })
            .collect()
    }

    async fn errors_shown(&mut self) -> usize {
        let mut n = 0;
        while let Ok(Received::Event(e)) =
            tokio::time::timeout(Duration::from_millis(20), self.events.recv()).await
        {
            n += usize::from(matches!(e.event, EngineEvent::PlaybackFailed { .. }));
        }
        n
    }
}

/// Where a try can be when something else happens.
#[derive(Debug, Clone, Copy)]
enum During {
    Wait,
    Lookup,
}

/// A song that broke, with its first try in the given stage.
async fn broken(during: During) -> Rig {
    let rig = Rig::new().await;
    rig.slow_lookups();
    rig.breaks().await;
    if let During::Lookup = during {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    rig
}

#[tokio::test(start_paused = true)]
async fn an_error_while_the_music_plays_on_changes_nothing() {
    let mut rig = Rig::new().await;
    rig.plays(MINUTE, 5).await;
    rig.breaks().await;
    rig.plays(MINUTE + 5_000, 20).await;
    rig.long_after().await;
    assert_eq!(rig.loads(), []);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Playing);
    assert_eq!(rig.errors_shown().await, 0);
}

#[tokio::test(start_paused = true)]
async fn an_error_the_music_soon_stops_after_is_still_recovered_from() {
    let mut rig = Rig::new().await;
    rig.plays(MINUTE, 5).await;
    rig.breaks().await;
    rig.plays(MINUTE + 5_000, 1).await;
    rig.long_after().await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE + 6_000)]);
}

#[tokio::test(start_paused = true)]
async fn what_was_left_in_the_buffer_does_not_hide_the_cut() {
    let mut rig = Rig::new().await;
    rig.say(PlayerEvent::Duration {
        entry: rig.ids[0],
        duration_ms: 240_000,
    })
    .await;
    rig.plays(MINUTE, 5).await;
    rig.breaks().await;
    rig.plays(MINUTE + 5_000, 2).await;
    rig.say(PlayerEvent::Ended { entry: rig.ids[0] }).await;
    rig.long_after().await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE + 7_000)], "once");
}

#[tokio::test(start_paused = true)]
async fn music_that_comes_back_by_itself_cancels_the_try() {
    let mut rig = broken(During::Lookup).await;
    rig.plays(MINUTE, 3).await;
    rig.long_after().await;
    assert_eq!(rig.loads(), []);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Playing);
    assert_eq!(rig.errors_shown().await, 0);
}

#[tokio::test(start_paused = true)]
async fn no_error_is_shown_once_the_music_is_back() {
    let mut rig = Rig::new().await;
    *rig.resolver.offline.lock().unwrap() = true;
    rig.breaks().await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    rig.plays(MINUTE, 5).await;
    rig.long_after().await;
    assert_eq!(rig.errors_shown().await, 0);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Playing);
}

#[tokio::test(start_paused = true)]
async fn pressing_play_starts_afresh_and_the_old_try_is_dropped() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        assert_eq!(rig.play(), [(rig.ids[0], MINUTE)], "{during:?}: at once");
        rig.long_after().await;
        assert_eq!(rig.loads(), [], "{during:?}: and only once");
    }
}

#[tokio::test(start_paused = true)]
async fn choosing_the_song_again_drops_the_old_try() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        rig.engine.play_entry(rig.ids[0], 5_000).await.unwrap();
        rig.long_after().await;
        assert_eq!(rig.loads(), [(rig.ids[0], 5_000)], "{during:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_skipped_song_does_not_come_back() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        rig.engine.next().await.unwrap();
        rig.long_after().await;
        assert_eq!(rig.loads(), [(rig.ids[1], 0)], "{during:?}");
        assert_eq!(rig.errors_shown().await, 0);
    }
}

#[tokio::test(start_paused = true)]
async fn pausing_cancels_the_try_and_play_goes_on_from_there() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        rig.engine.pause();
        // The broken player still has something to say.
        rig.say(rig.state(PlaybackState::Buffering)).await;
        rig.long_after().await;
        assert_eq!(rig.loads(), [], "{during:?}");
        assert_eq!(rig.engine.playback_state(), PlaybackState::Paused);
        assert_eq!(rig.errors_shown().await, 0);

        assert_eq!(rig.play(), [(rig.ids[0], MINUTE)], "{during:?}");
        rig.long_after().await;
        assert_eq!(rig.loads(), [], "{during:?}: only once");
    }
}

#[tokio::test(start_paused = true)]
async fn a_stream_that_breaks_while_paused_waits_for_play() {
    let mut rig = Rig::new().await;
    rig.engine.pause();
    rig.say(rig.state(PlaybackState::Paused)).await;
    rig.breaks().await;
    rig.long_after().await;
    assert_eq!(rig.loads(), []);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Paused);
    assert_eq!(rig.errors_shown().await, 0);
    rig.engine.seek(90_000);
    assert_eq!(rig.play(), [(rig.ids[0], 90_000)]);
}

#[tokio::test(start_paused = true)]
async fn clearing_the_queue_cancels_the_try() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        rig.engine.edit_queue(|q| q.clear(None)).unwrap();
        rig.long_after().await;
        assert_eq!(rig.loads(), [], "{during:?}");
        assert_eq!(rig.engine.playback_state(), PlaybackState::Idle);
    }
}

#[tokio::test(start_paused = true)]
async fn moving_the_slider_replaces_the_old_place() {
    for during in [During::Wait, During::Lookup] {
        let mut rig = broken(during).await;
        rig.engine.seek(90_000);
        rig.long_after().await;
        assert_eq!(rig.loads(), [(rig.ids[0], 90_000)], "{during:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn refreshing_home_leaves_a_recovering_song_alone() {
    let mut rig = broken(During::Wait).await;
    rig.engine.home().await;
    rig.long_after().await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)], "the one try");
    rig.plays(MINUTE, 3).await;
    rig.engine.home().await;
    rig.long_after().await;
    assert_eq!(rig.sent(), []);
}

#[tokio::test(start_paused = true)]
async fn tries_end_with_the_app() {
    let rig = broken(During::Wait).await;
    let (engine, mut cmds) = engine_in(rig.data_dir.clone(), rig.resolver.clone());
    rig.long_after().await;
    assert!(cmds.0.try_recv().is_err(), "nothing plays by itself");
    assert_ne!(engine.playback_state(), PlaybackState::Error);
}

/// However many errors arrive, one try runs at a time and there are only so many.
#[tokio::test(start_paused = true)]
async fn errors_never_start_a_second_recovery() {
    let mut rig = Rig::new().await;
    *rig.resolver.offline.lock().unwrap() = true;
    for _ in 0..30 {
        rig.breaks().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    rig.long_after().await;
    assert_eq!(rig.errors_shown().await, 1);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Error);
}

/// A stream that broke off can look like a damaged file. Only a decode error from the
/// song loaded afresh means that it can't be played.
#[tokio::test(start_paused = true)]
async fn a_decode_error_from_the_broken_stream_does_not_end_the_recovery() {
    let mut rig = broken(During::Wait).await;
    let decode = || PlayerEvent::Error {
        entry: Some(rig.ids[0]),
        kind: PlayerErrorKind::Decode,
        message: "invalid data".into(),
    };
    rig.say(decode()).await;
    rig.long_after().await;
    let again = decode();
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)]);
    assert_eq!(rig.errors_shown().await, 0);

    rig.say(again).await;
    rig.long_after().await;
    assert_eq!(rig.loads(), [], "no more tries");
    assert_eq!(rig.errors_shown().await, 1);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Error);
}

/// Android can end the app's window and player and keep the process. The next window
/// brings a new player, which has nothing loaded.
#[tokio::test(start_paused = true)]
async fn a_new_player_gets_the_song_again_from_its_place() {
    let mut rig = Rig::new().await;
    rig.engine.pause();
    rig.say(rig.state(PlaybackState::Paused)).await;
    rig.engine.player_replaced();
    rig.sent();
    assert_eq!(rig.engine.playback_state(), PlaybackState::Paused);
    assert_eq!(rig.play(), [(rig.ids[0], MINUTE)]);
}

struct Quieter(&'static str);

impl AudioFilter for Quieter {
    fn id(&self) -> &str {
        self.0
    }
    fn order(&self) -> i32 {
        0
    }
    fn enabled(&self) -> bool {
        true
    }
    fn segments(&self, _: &FilterContext) -> Vec<FilterSegment> {
        vec![FilterSegment::gain(self.0, -3.0)]
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_player_gets_the_filters_and_does_not_start_by_itself() {
    let mut rig = Rig::new().await;
    for id in ["tuning", "equalizer"] {
        rig.engine.set_filter(Arc::new(Quieter(id))).unwrap();
    }
    rig.sent();
    rig.engine.player_replaced();
    rig.long_after().await;
    match &rig.sent()[..] {
        [PlayerCommand::SetFilters { af }] => assert_eq!(af.matches("g=-3.00").count(), 2),
        other => panic!("expected every filter in one chain, got {other:?}"),
    }
    assert_eq!(rig.engine.playback_state(), PlaybackState::Paused);
}

/// At the first start there is nothing to put back.
#[tokio::test(start_paused = true)]
async fn the_first_player_changes_nothing() {
    let rig = Rig::new().await;
    let (engine, mut cmds) = engine_in(rig.data_dir.join("new"), rig.resolver.clone());
    engine.player_replaced();
    assert!(cmds.0.try_recv().is_err());
    assert_eq!(engine.playback_state(), PlaybackState::Idle);
}

/// The new player numbers its reports from 1 again. They must not pass for old ones.
#[tokio::test(start_paused = true)]
async fn a_new_player_is_heard_although_the_last_one_said_much_more() {
    let mut rig = Rig::new().await;
    let entry = rig.ids[0];
    let position = |load, seq, position_ms| PlayerReport {
        load,
        seq,
        event: PlayerEvent::Position {
            entry,
            position_ms,
            sampled_at_unix_ms: 0,
        },
    };
    let state = |load, seq, state| PlayerReport {
        load,
        seq,
        event: PlayerEvent::State {
            entry: Some(entry),
            state,
        },
    };
    let e = rig.engine.clone();
    e.on_player_report(position(1, 5_000, MINUTE))
        .await
        .unwrap();
    e.pause();
    e.player_replaced();
    // The last player's words arrive late.
    e.on_player_report(position(1, 5_001, 5)).await.unwrap();
    rig.sent();
    e.resume();
    let load = 'load: {
        for _ in 0..1_000 {
            for c in rig.sent() {
                if let PlayerCommand::Load { load, start_ms, .. } = c {
                    assert_eq!(start_ms, MINUTE);
                    break 'load load;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("nothing was loaded");
    };
    e.on_player_report(state(load, 1, PlaybackState::Playing))
        .await
        .unwrap();
    assert_eq!(e.playback_state(), PlaybackState::Playing);
}
