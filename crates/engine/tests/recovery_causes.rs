//! Each cause of a stopped song gets its own answer, the screens are told what is going
//! on, and what happened ends up in one report.
#![allow(clippy::unwrap_used)]
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_diagnostics::{Category, Diagnostics, Incident, Outcome};
use music_engine::{Connection, Engine, OFFLINE_WAIT, PlayerCommands, Registry, TroubleState};

/// Fails with the errors queued up for one song, and finds every other.
#[derive(Default)]
struct Scripted {
    /// Which song they are for.
    failing: Mutex<(String, VecDeque<Error>)>,
    lookups: Mutex<u32>,
}

#[async_trait]
impl StreamResolver for Scripted {
    fn id(&self) -> &str {
        "scripted"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        let mut failing = self.failing.lock().unwrap();
        if failing.0 == t.local() {
            *self.lookups.lock().unwrap() += 1;
            if let Some(e) = failing.1.pop_front() {
                return Err(e);
            }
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
            resolved_by: "scripted".into(),
        })
    }
}

fn track(id: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": id, "title": "A Private Title", "artists": [], "album": null,
        "duration_ms": null, "track_number": null, "disc_number": null, "year": null,
        "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
    }))
    .unwrap()
}

struct Rig {
    engine: Engine,
    cmds: PlayerCommands,
    resolver: Arc<Scripted>,
    ids: Vec<QueueEntryId>,
    diagnostics: Diagnostics,
    dir: tempfile::TempDir,
}

const MINUTE: u64 = 60_000;

impl Rig {
    /// Two songs queued. The first one played to 1:00.
    async fn new() -> Self {
        Self::with(Features::default(), "fake:dQw4w9WgXcQ").await
    }

    async fn with(features: Features, first: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let diagnostics = Diagnostics::open(&dir.path().join("diagnostics"));
        let resolver = Arc::new(Scripted::default());
        let env = HostEnv {
            os: Os::Linux,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            cache_dir: dir.path().join("cache"),
            data_dir: dir.path().into(),
            music_root: "/tmp/m".into(),
            library_dirs: vec![],
        };
        let reg = Registry::new()
            .with_features(features)
            .with_diagnostics(diagnostics.clone())
            .with_resolver(resolver.clone())
            .unwrap();
        let (engine, cmds) = Engine::new(env, reg);
        let ids = engine.enqueue(vec![track(first), track("fake:b")]);
        engine.play_entry(ids[0], 0).await.unwrap();
        let mut rig = Self {
            engine,
            cmds,
            resolver,
            ids,
            diagnostics,
            dir,
        };
        rig.network(Some(true), "Wi-Fi");
        rig.at(MINUTE).await;
        rig.loads();
        rig
    }

    fn network(&self, online: Option<bool>, kind: &str) {
        self.engine.set_connection(Connection {
            online,
            kind: kind.into(),
            ..Default::default()
        });
    }

    /// The lookups of the playing song from now on.
    fn lookups_fail_with(&self, errors: impl IntoIterator<Item = Error>) {
        let playing = self.engine.queue_snapshot().entries[0].track.id.clone();
        self.song_fails_with(playing.local(), errors);
    }

    fn song_fails_with(&self, song: &str, errors: impl IntoIterator<Item = Error>) {
        *self.resolver.failing.lock().unwrap() = (song.into(), errors.into_iter().collect());
        *self.resolver.lookups.lock().unwrap() = 0;
    }

    /// Lookups of the failing song.
    fn lookups(&self) -> u32 {
        *self.resolver.lookups.lock().unwrap()
    }

    /// Replaces the second song by one that nobody has looked up yet and that fails.
    fn next_song_fails_with(&self, errors: impl IntoIterator<Item = Error>) -> QueueEntryId {
        self.song_fails_with("c", errors);
        self.engine
            .edit_queue(|q| {
                let b = q.snapshot().entries[1].id;
                q.remove(None, b)
            })
            .unwrap();
        self.engine.enqueue(vec![track("fake:c")])[0]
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

    async fn plays(&self, from: u64, seconds: u64) {
        for s in 1..=seconds {
            wait(1_000).await;
            self.at(from + s * 1000).await;
        }
    }

    async fn breaks(&self) {
        self.breaks_with(
            PlayerErrorKind::Network,
            "Failed to open http://127.0.0.1/a/x",
        )
        .await;
    }

    async fn breaks_with(&self, kind: PlayerErrorKind, message: &str) {
        let (engine, entry, message) = (self.engine.clone(), self.ids[0], message.to_owned());
        tokio::spawn(async move {
            engine
                .on_player_event(PlayerEvent::Error {
                    entry: Some(entry),
                    kind,
                    message,
                })
                .await
        });
        wait(10).await;
    }

    /// The songs handed to the player since the last look, and from where.
    fn loads(&mut self) -> Vec<(QueueEntryId, u64)> {
        std::iter::from_fn(|| self.cmds.0.try_recv().ok())
            .filter_map(|c| match c {
                PlayerCommand::Load {
                    entry, start_ms, ..
                } => Some((entry, start_ms)),
                _ => None,
            })
            .collect()
    }

    /// What the screens say: the state, the try and out of how many.
    fn shown(&self) -> Option<(TroubleState, u32, u32)> {
        let t = self.engine.trouble().borrow().clone()?;
        Some((t.state, t.attempt, t.attempts))
    }

    fn report(&self) -> Incident {
        let all = self.diagnostics.incidents();
        assert_eq!(all.len(), 1, "{all:#?}");
        all[0].clone()
    }
}

async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(start_paused = true)]
async fn a_short_loss_becomes_one_recovered_report() {
    let mut rig = Rig::new().await;
    rig.breaks().await;
    assert_eq!(rig.shown(), Some((TroubleState::Reconnecting, 1, 4)));
    wait(1_000).await;
    rig.breaks().await;
    assert_eq!(rig.shown(), Some((TroubleState::Reconnecting, 2, 4)));
    wait(3_000).await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE); 2]);
    rig.at(MINUTE).await;
    rig.plays(MINUTE, 3).await;
    assert_eq!(rig.shown(), None, "gone as soon as the music is back");
    assert!(rig.diagnostics.incidents().is_empty(), "too early to tell");
    rig.plays(MINUTE + 3_000, 10).await;

    let r = rig.report();
    assert_eq!(
        (r.category, r.code.as_str()),
        (Category::Recovered, "network")
    );
    let f = &r.facts;
    assert_eq!(f.outcome, Some(Outcome::Recovered));
    assert_eq!((f.attempts, f.position_ms), (Some(2), Some(MINUTE)));
    assert_eq!(f.position_kept, Some(true));
    assert_eq!(f.connection.as_deref(), Some("Wi-Fi"));
    assert!((3_000..7_000).contains(&f.elapsed_ms.unwrap()), "{f:?}");
}

#[tokio::test(start_paused = true)]
async fn giving_up_says_so_and_reports_the_whole_story() {
    let mut rig = Rig::new().await;
    for _ in 0..5 {
        rig.breaks().await;
        wait(11_000).await;
    }
    assert_eq!(rig.loads().len(), 4);
    assert_eq!(rig.shown(), Some((TroubleState::Failed, 4, 4)));
    let r = rig.report();
    assert_eq!(r.category, Category::Playback);
    assert_eq!(r.facts.outcome, Some(Outcome::Failed));
    assert_eq!(r.facts.attempts, Some(4));
    assert_eq!(r.facts.position_kept, Some(true));
    let shown = rig.engine.trouble().borrow().clone().unwrap();
    assert_eq!(shown.incident, Some(r.id), "the screen can open its report");
    let story: Vec<_> = r.timeline.iter().map(|s| s.text.as_str()).collect();
    assert!(story.contains(&"try 4 in 10.0 s"), "{story:#?}");

    // Nothing says which song it was, or carries a link.
    rig.diagnostics.flush();
    for f in std::fs::read_dir(rig.dir.path().join("diagnostics")).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        for private in ["dQw4w9WgXcQ", "Private", "http:", "example"] {
            assert!(!text.contains(private), "{private} in {text}");
        }
    }

    // Choosing it again takes the error off the screen.
    rig.engine.play_entry(rig.ids[0], 0).await.unwrap();
    assert_eq!(rig.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn without_a_network_it_waits_and_goes_on_when_that_is_back() {
    let mut rig = Rig::new().await;
    rig.network(Some(false), "no connection");
    rig.breaks().await;
    assert_eq!(
        rig.shown(),
        Some((TroubleState::WaitingForConnection, 0, 4))
    );
    wait(120_000).await;
    assert_eq!(rig.loads(), [], "nothing is tried in vain");
    rig.network(Some(true), "mobile data");
    wait(600).await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)]);
    rig.at(MINUTE).await;
    rig.plays(MINUTE, 11).await;
    let r = rig.report();
    assert_eq!(
        (r.category, r.code.as_str()),
        (Category::Recovered, "no_internet")
    );
}

#[tokio::test(start_paused = true)]
async fn the_network_staying_away_ends_the_wait() {
    let mut rig = Rig::new().await;
    rig.network(Some(false), "no connection");
    rig.breaks().await;
    tokio::time::sleep(OFFLINE_WAIT + Duration::from_secs(1)).await;
    assert_eq!(rig.engine.playback_state(), PlaybackState::Error);
    assert_eq!(rig.report().facts.outcome, Some(Outcome::Failed));
    // No music out of nowhere later on.
    rig.network(Some(true), "Wi-Fi");
    wait(60_000).await;
    assert_eq!(rig.loads(), []);
}

#[tokio::test(start_paused = true)]
async fn losing_the_network_during_a_wait_does_not_spend_the_try() {
    let mut rig = Rig::new().await;
    rig.breaks().await;
    rig.network(Some(false), "no connection");
    wait(30_000).await;
    assert_eq!(rig.shown().unwrap().0, TroubleState::WaitingForConnection);
    rig.network(Some(true), "Wi-Fi");
    wait(600).await;
    assert_eq!(rig.loads().len(), 1);
    rig.breaks().await;
    assert_eq!(rig.shown(), Some((TroubleState::Reconnecting, 1, 4)));
}

#[tokio::test(start_paused = true)]
async fn another_network_is_tried_at_once() {
    let mut rig = Rig::new().await;
    for _ in 0..3 {
        rig.breaks().await;
        wait(5_100).await;
    }
    rig.loads();
    rig.breaks().await; // The next try would be in 10 seconds.
    rig.network(Some(true), "mobile data");
    wait(600).await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)]);
    wait(60_000).await;
    assert_eq!(rig.loads(), [], "once");
}

/// The rules for old tries also hold while waiting for a network.
#[tokio::test(start_paused = true)]
async fn stepping_in_while_offline_cancels_the_wait_and_is_reported() {
    for skip in [true, false] {
        let mut rig = Rig::new().await;
        rig.network(Some(false), "no connection");
        rig.breaks().await;
        if skip {
            rig.engine.next().await.unwrap();
        } else {
            rig.engine.pause();
        }
        assert_eq!(rig.shown(), None);
        rig.loads();
        rig.network(Some(true), "Wi-Fi");
        wait(60_000).await;
        assert_eq!(rig.loads(), [], "skip: {skip}");
        let r = rig.report();
        assert_eq!(r.facts.outcome, Some(Outcome::Cancelled));
        let by = if skip {
            "something else was chosen"
        } else {
            "paused"
        };
        assert_eq!(r.facts.ended_by.as_deref(), Some(by));
    }
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_is_waited_out_as_told() {
    let mut rig = Rig::new().await;
    rig.lookups_fail_with([Error::RateLimited {
        retry_after_ms: Some(40_000),
    }]);
    rig.breaks().await;
    wait(1_000).await;
    assert_eq!(rig.shown().unwrap().0, TroubleState::WaitingForProvider);
    wait(38_000).await;
    assert_eq!(rig.loads(), []);
    wait(2_000).await;
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)]);
}

#[tokio::test(start_paused = true)]
async fn a_long_rate_limit_is_said_not_waited_for() {
    let rig = Rig::new().await;
    rig.lookups_fail_with([Error::RateLimited {
        retry_after_ms: Some(3_600_000),
    }]);
    rig.breaks().await;
    wait(1_000).await;
    let t = rig.engine.trouble().borrow().clone().unwrap();
    assert_eq!(t.state, TroubleState::Failed);
    assert!(matches!(t.error, Error::RateLimited { .. }));
    assert!(t.next_at.is_some(), "when to come back is said");
}

#[tokio::test(start_paused = true)]
async fn a_bot_check_is_asked_about_once_more_at_most() {
    let rig = Rig::new().await;
    let blocked = Error::BlockedByProvider {
        retry_after_ms: None,
    };
    rig.lookups_fail_with(vec![blocked; 10]);
    rig.breaks().await;
    wait(60_000).await;
    assert_eq!(rig.lookups(), 2);
    assert_eq!(rig.report().code, "blocked");
}

#[tokio::test(start_paused = true)]
async fn a_removed_song_is_not_tried_again() {
    let rig = Rig::new().await;
    rig.lookups_fail_with(vec![
        Error::Unavailable {
            reason: UnavailableReason::Removed
        };
        10
    ]);
    rig.breaks().await;
    wait(60_000).await;
    assert_eq!(rig.lookups(), 1);
    assert_eq!(rig.report().code, "gone");
}

/// Its file was deleted: the screens offer a rescan for `NotFound`.
#[tokio::test(start_paused = true)]
async fn a_deleted_local_file_is_found_out_without_waiting_for_a_network() {
    let rig = Rig::with(Features::default(), "local:song-one").await;
    rig.network(Some(false), "no connection");
    rig.lookups_fail_with([Error::not_found("local file")]);
    rig.breaks_with(PlayerErrorKind::Other, "Failed to open /sdcard/x.mp3")
        .await;
    wait(1_000).await;
    let t = rig.engine.trouble().borrow().clone().unwrap();
    assert_eq!(t.state, TroubleState::Failed);
    assert!(matches!(t.error, Error::NotFound { .. }));
}

#[tokio::test(start_paused = true)]
async fn the_next_song_waits_for_the_network_too() {
    let mut rig = Rig::new().await;
    rig.network(Some(false), "no connection");
    let c = rig.next_song_fails_with(vec![Error::Offline; 3]);
    let (engine, entry) = (rig.engine.clone(), rig.ids[0]);
    tokio::spawn(async move { engine.on_player_event(PlayerEvent::Ended { entry }).await });
    wait(60_000).await;
    assert_eq!(rig.loads(), []);
    assert_eq!(rig.shown().unwrap().0, TroubleState::WaitingForConnection);
    rig.network(Some(true), "Wi-Fi");
    wait(5_000).await;
    assert_eq!(rig.loads(), [(c, 0)]);
}

/// A player can say more than once that a song ended. While its repeat waits for the
/// network, that is still about the time before.
#[tokio::test(start_paused = true)]
async fn a_repeated_song_that_waits_is_not_skipped_by_an_old_end() {
    let mut rig = Rig::new().await;
    rig.engine
        .edit_queue(|q| q.set_repeat(None, music_engine::RepeatMode::One))
        .unwrap();
    let entry = rig.ids[0];
    rig.say(PlayerEvent::Duration {
        entry,
        duration_ms: MINUTE,
    })
    .await;
    rig.network(Some(false), "none");
    rig.lookups_fail_with(vec![Error::Offline; 3]);
    let engine = rig.engine.clone();
    tokio::spawn(async move { engine.on_player_event(PlayerEvent::Ended { entry }).await });
    wait(5_000).await;
    assert_eq!(rig.shown().unwrap().0, TroubleState::WaitingForConnection);
    rig.say(PlayerEvent::Ended { entry }).await;
    assert_eq!(rig.shown().unwrap().0, TroubleState::WaitingForConnection);
    rig.network(Some(true), "Wi-Fi");
    wait(5_000).await;
    assert_eq!(rig.loads(), [(entry, 0)]);
}

/// Somebody is looking at the screen: they are told, not kept waiting.
#[tokio::test(start_paused = true)]
async fn a_song_chosen_without_a_network_fails_soon() {
    let rig = Rig::new().await;
    rig.network(Some(false), "no connection");
    rig.next_song_fails_with(vec![Error::Offline; 10]);
    let r = tokio::time::timeout(Duration::from_secs(5), rig.engine.next()).await;
    assert!(matches!(r, Ok(Err(Error::Offline))), "{r:?}");
}

#[tokio::test(start_paused = true)]
async fn an_error_the_music_plays_on_after_is_no_incident() {
    let rig = Rig::new().await;
    rig.plays(MINUTE, 3).await;
    rig.breaks().await;
    assert_eq!(rig.shown(), None);
    rig.plays(MINUTE + 3_000, 30).await;
    assert!(rig.diagnostics.incidents().is_empty());
}

#[tokio::test(start_paused = true)]
async fn with_auto_recovery_off_play_still_goes_on_from_there() {
    let features = Features::default().without(Feature::AutoRecovery);
    let mut rig = Rig::with(features, "fake:a").await;
    rig.breaks().await;
    wait(60_000).await;
    assert_eq!(rig.loads(), []);
    assert_eq!(rig.engine.playback_state(), PlaybackState::Error);
    rig.engine.play_entry(rig.ids[0], 0).await.unwrap();
    assert_eq!(rig.loads(), [(rig.ids[0], MINUTE)]);
}

#[tokio::test(start_paused = true)]
async fn a_song_that_cannot_be_played_is_passed_over_and_named() {
    let mut rig = Rig::new().await;
    let removed = Error::Unavailable {
        reason: UnavailableReason::Removed,
    };
    let c = rig.next_song_fails_with(vec![removed.clone(); 5]);
    let d = rig.engine.enqueue(vec![track("fake:d")])[0];
    let mut events = rig.engine.subscribe();
    rig.say(PlayerEvent::Ended { entry: rig.ids[0] }).await;
    assert_eq!(rig.loads(), [(d, 0)], "not {c:?}");
    let mut skipped = vec![];
    while let Ok(music_engine::bus::Received::Event(e)) =
        tokio::time::timeout(Duration::from_millis(20), events.recv()).await
    {
        if let EngineEvent::SongSkipped { track, error } = e.event {
            skipped.push((track.to_string(), error));
        }
    }
    assert_eq!(skipped, [("fake:c".to_owned(), removed)]);
    assert_eq!(
        rig.shown(),
        None,
        "the next song plays, so no error stays up"
    );
    assert_eq!(rig.report().code, "gone");
}
