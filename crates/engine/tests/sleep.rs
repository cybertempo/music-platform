//! The sleep timer: when it ends, nothing may start the music again by itself.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{
    EndBehaviour, Engine, MAX_SLEEP, PlayerCommands, QueuePoint, Registry, RepeatMode, SleepAfter,
    SleepTimer,
};
use tokio::sync::Semaphore;

/// Resolves and radio wait while `held`, one permit each.
struct Net {
    /// Radio and playlists fail.
    offline: AtomicBool,
    held: AtomicBool,
    gate: Semaphore,
    waiting: AtomicUsize,
    source: SourceId,
}

impl Net {
    async fn pass(&self) {
        if self.held.load(SeqCst) {
            self.waiting.fetch_add(1, SeqCst);
            self.gate.acquire().await.unwrap().forget();
        }
    }
    fn online(&self) -> Result<()> {
        match self.offline.load(SeqCst) {
            true => Err(Error::Offline),
            false => Ok(()),
        }
    }
    async fn until_waiting(&self) {
        while self.waiting.load(SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    fn release(&self) {
        self.held.store(false, SeqCst);
        self.gate.add_permits(100);
    }
}

#[async_trait]
impl StreamResolver for Net {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        self.pass().await;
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
            resolved_by: "fake".into(),
        })
    }
}

#[async_trait]
impl MusicSource for Net {
    fn id(&self) -> &SourceId {
        &self.source
    }
    fn display_name(&self) -> &str {
        "Fake"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            radio: true,
            playlists: true,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        Ok(track(id.local()))
    }
    async fn radio(&self, _: &TrackId, _: Option<&Continuation>) -> Result<Page<Track>> {
        self.pass().await;
        self.online()?;
        Ok(Page {
            items: vec![track("radio1"), track("radio2")],
            next: None,
        })
    }
    async fn playlist(&self, id: &PlaylistId) -> Result<Playlist> {
        Ok(Playlist {
            id: id.clone(),
            title: "List".into(),
            owner: None,
            description: None,
            track_count: None,
            artwork: vec![],
            revision: None,
        })
    }
    async fn playlist_tracks(
        &self,
        _: &PlaylistId,
        _: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        self.pass().await;
        self.online()?;
        Ok(Page {
            items: vec![track("list1"), track("list2")],
            next: None,
        })
    }
}

fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
        "duration_ms": null, "track_number": null, "disc_number": null, "year": null,
        "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
    }))
    .unwrap()
}

struct Rig {
    engine: Engine,
    commands: PlayerCommands,
    net: Arc<Net>,
    _dir: tempfile::TempDir,
}

impl Rig {
    fn with(features: Features) -> Self {
        let net = Arc::new(Net {
            offline: AtomicBool::new(false),
            held: AtomicBool::new(false),
            gate: Semaphore::new(0),
            waiting: AtomicUsize::new(0),
            source: SourceId::new("fake").unwrap(),
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let env = HostEnv {
            os: Os::Linux,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            data_dir: dir.path().join("data"),
            cache_dir: dir.path().join("cache"),
            music_root: dir.path().join("music"),
            library_dirs: vec![],
        };
        let reg = Registry::new()
            .with_features(features)
            .with_resolver(net.clone())
            .unwrap()
            .with_source(net.clone())
            .unwrap();
        let (engine, commands) = Engine::new(env, reg);
        Self {
            engine,
            commands,
            net,
            _dir: dir,
        }
    }

    /// `songs` queued, the first one playing.
    async fn playing(songs: &[&str]) -> Self {
        let mut r = Self::with(Feature::ALL.iter().copied().collect());
        let ids = r.engine.enqueue(songs.iter().map(|s| track(s)).collect());
        r.engine.play_entry(ids[0], 0).await.unwrap();
        r.report(PlaybackState::Playing).await;
        r.sent().await;
        r
    }

    fn sleep(&self, after: SleepAfter, fade_out: bool) {
        self.engine
            .set_sleep_timer(Some(SleepTimer { after, fade_out }))
            .unwrap();
    }

    fn title(&self) -> String {
        let q = self.engine.queue_snapshot();
        let e = q.entries.iter().find(|e| Some(e.id) == q.current).unwrap();
        e.track.title.clone()
    }

    fn current(&self) -> QueueEntryId {
        self.engine.queue_snapshot().current.unwrap()
    }

    async fn report(&self, state: PlaybackState) {
        let entry = Some(self.current());
        let ev = PlayerEvent::State { entry, state };
        self.engine.on_player_event(ev).await.unwrap();
    }

    async fn end_song(&self) {
        let entry = self.current();
        let ev = PlayerEvent::Ended { entry };
        self.engine.on_player_event(ev).await.unwrap();
    }

    async fn at(&self, position_ms: u64) {
        let ev = PlayerEvent::Position {
            entry: self.current(),
            position_ms,
            sampled_at_unix_ms: 0,
        };
        self.engine.on_player_event(ev).await.unwrap();
    }

    async fn ended(&self, n: u32) {
        let mut view = self.engine.sleep_timer();
        let wait = view.wait_for(|v| v.ended == n);
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("the timer should have ended")
            .unwrap();
    }

    /// What the player was told since the last call, once things have settled.
    async fn sent(&mut self) -> Vec<PlayerCommand> {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let mut out = vec![];
        while let Ok(c) = self.commands.0.try_recv() {
            out.push(c);
        }
        out
    }
}

fn volumes(sent: &[PlayerCommand]) -> Vec<f32> {
    sent.iter()
        .filter_map(|c| match c {
            PlayerCommand::SetVolume { volume } => Some(*volume),
            _ => None,
        })
        .collect()
}

/// Whether the player was told to make sound.
fn starts(sent: &[PlayerCommand]) -> bool {
    sent.iter().any(|c| {
        matches!(
            c,
            PlayerCommand::Play | PlayerCommand::Load { autoplay: true, .. }
        )
    })
}

const SOON: SleepAfter = SleepAfter::Time(Duration::from_millis(200));

#[tokio::test]
async fn time_runs_out_and_music_pauses_where_it_was() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SOON, false);
    let v = *r.engine.sleep_timer().borrow();
    assert!(v.timer.is_some() && v.ends_at_unix_ms.is_some() && v.songs_left.is_none());
    r.ended(1).await;
    assert_eq!(r.sent().await, vec![PlayerCommand::Pause]);
    assert_eq!(r.title(), "a");
    assert!(r.engine.sleep_timer().borrow().timer.is_none());
    // In the morning Play simply carries on.
    r.engine.resume();
    assert_eq!(r.sent().await, vec![PlayerCommand::Play]);
}

#[tokio::test]
async fn fade_goes_down_smoothly_then_the_volume_comes_back_after_the_pause() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SleepAfter::Time(Duration::from_millis(1200)), true);
    r.ended(1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let sent = r.sent().await;
    let paused = sent.iter().position(|c| *c == PlayerCommand::Pause);
    let paused = paused.unwrap();
    let down = volumes(&sent[..paused]);
    assert!(down.len() >= 3, "{down:?}");
    assert!(down.windows(2).all(|w| w[1] < w[0]), "{down:?}");
    assert_eq!(volumes(&sent[paused..]), vec![1.0]);
}

#[tokio::test]
async fn turning_it_off_during_the_fade_restores_the_volume_and_keeps_playing() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SleepAfter::Time(Duration::from_millis(800)), true);
    tokio::time::sleep(Duration::from_millis(550)).await;
    r.engine.set_sleep_timer(None).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let sent = r.sent().await;
    assert_eq!(volumes(&sent).last(), Some(&1.0));
    assert!(!sent.contains(&PlayerCommand::Pause));
    assert_eq!(r.engine.sleep_timer().borrow().ended, 0);
}

#[tokio::test]
async fn a_new_timer_replaces_the_old_one() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SOON, false);
    r.sleep(SleepAfter::Time(Duration::from_secs(60)), false);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!r.sent().await.contains(&PlayerCommand::Pause));
}

#[tokio::test]
async fn end_of_song_stops_and_play_carries_on_with_the_next() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SleepAfter::EndOfSong, false);
    r.end_song().await;
    let sent = r.sent().await;
    assert!(sent.contains(&PlayerCommand::Stop) && !starts(&sent));
    assert_eq!(r.engine.sleep_timer().borrow().ended, 1);
    assert_eq!(r.title(), "b");
    r.engine.resume();
    let sent = r.sent().await;
    let b = r.current();
    assert!(sent.iter().any(
        |c| matches!(c, PlayerCommand::Load { entry, start_ms: 0, autoplay: true, .. } if *entry == b)
    ));
}

#[tokio::test]
async fn end_of_song_beats_repeat_one() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.engine
        .edit_queue(|q| q.set_repeat(None, RepeatMode::One))
        .unwrap();
    r.sleep(SleepAfter::EndOfSong, false);
    r.end_song().await;
    assert!(!starts(&r.sent().await));
    assert_eq!(r.title(), "a");
}

#[tokio::test]
async fn songs_are_counted_and_skips_are_not() {
    let mut r = Rig::playing(&["a", "b", "c", "d"]).await;
    r.sleep(SleepAfter::Songs(2), false);
    r.engine.next().await.unwrap();
    assert_eq!(r.engine.sleep_timer().borrow().songs_left, Some(2));
    r.end_song().await;
    assert_eq!(r.engine.sleep_timer().borrow().songs_left, Some(1));
    assert!(starts(&r.sent().await));
    r.end_song().await;
    assert!(!starts(&r.sent().await));
    assert_eq!(r.title(), "d");
}

#[tokio::test]
async fn the_last_song_fades_at_its_end_and_a_skip_undoes_it() {
    let mut r = Rig::playing(&["a", "b", "c"]).await;
    r.sleep(SleepAfter::EndOfSong, true);
    let ev = PlayerEvent::Duration {
        entry: r.current(),
        duration_ms: 100_000,
    };
    r.engine.on_player_event(ev).await.unwrap();
    r.at(50_000).await;
    assert!(volumes(&r.sent().await).is_empty());
    r.at(95_000).await;
    let low = volumes(&r.sent().await);
    assert!(
        low.iter().all(|v| (0.4..=0.5).contains(v)) && !low.is_empty(),
        "{low:?}"
    );
    r.engine.next().await.unwrap();
    assert_eq!(volumes(&r.sent().await).last(), Some(&1.0));
}

#[tokio::test]
async fn nothing_is_preloaded_after_the_last_song() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SleepAfter::EndOfSong, false);
    assert_eq!(r.sent().await, vec![PlayerCommand::ClearPreload]);
    r.engine.set_sleep_timer(None).unwrap();
    assert!(matches!(
        r.sent().await[..],
        [PlayerCommand::Preload { .. }]
    ));
}

#[tokio::test]
async fn a_radio_fetch_that_finishes_after_the_end_does_not_play() {
    let mut r = Rig::playing(&["a"]).await;
    r.net.held.store(true, SeqCst);
    r.engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    r.net.until_waiting().await;
    let engine = r.engine.clone();
    let entry = r.current();
    let ending =
        tokio::spawn(async move { engine.on_player_event(PlayerEvent::Ended { entry }).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    r.sleep(SOON, false);
    r.ended(1).await;
    r.net.release();
    ending.await.unwrap().unwrap();
    let sent = r.sent().await;
    assert!(!starts(&sent), "{sent:?}");
    assert_ne!(r.title(), "a", "radio is queued for later");
}

#[tokio::test]
async fn a_retry_that_finishes_after_the_end_does_not_play() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.net.held.store(true, SeqCst);
    let engine = r.engine.clone();
    let ev = PlayerEvent::Error {
        entry: Some(r.current()),
        kind: PlayerErrorKind::Network,
        message: "dropped".into(),
    };
    let retry = tokio::spawn(async move { engine.on_player_event(ev).await });
    r.net.until_waiting().await;
    r.sleep(SOON, false);
    r.ended(1).await;
    r.net.release();
    retry.await.unwrap().unwrap();
    let sent = r.sent().await;
    assert!(!starts(&sent), "{sent:?}");
}

#[tokio::test]
async fn a_song_ending_just_after_the_timer_does_not_start_the_next() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SOON, false);
    r.ended(1).await;
    r.end_song().await;
    let sent = r.sent().await;
    assert!(!starts(&sent), "{sent:?}");
}

#[tokio::test]
async fn without_a_timer_songs_still_follow_each_other() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.end_song().await;
    assert!(starts(&r.sent().await));
    assert_eq!(r.title(), "b");
}

#[tokio::test]
async fn refuses_nonsense_and_a_build_without_it() {
    let r = Rig::playing(&["a"]).await;
    for after in [
        SleepAfter::Time(Duration::ZERO),
        SleepAfter::Time(MAX_SLEEP + Duration::from_secs(1)),
        SleepAfter::Songs(0),
        SleepAfter::Songs(1000),
    ] {
        let timer = Some(SleepTimer {
            after,
            fade_out: false,
        });
        assert!(matches!(
            r.engine.set_sleep_timer(timer),
            Err(Error::Invalid { .. })
        ));
    }
    let all = Feature::ALL.iter().copied().collect::<Features>();
    let off = Rig::with(all.without(Feature::SleepTimer));
    let timer = Some(SleepTimer {
        after: SleepAfter::EndOfSong,
        fade_out: false,
    });
    assert!(matches!(
        off.engine.set_sleep_timer(timer),
        Err(Error::Unsupported { .. })
    ));
}

/// What can follow the queue's last song, and the first song it brings.
const FOLLOWERS: [(&str, &str); 3] = [
    ("linked", "list1"),
    ("radio", "radio1"),
    ("fallback", "list1"),
];

impl Rig {
    /// Offline at the last song, "a", with `what` to come after it.
    async fn before(what: &str) -> Self {
        let mut r = Self::playing(&["a"]).await;
        r.net.offline.store(true, SeqCst);
        let list: PlaylistId = "fake:list".parse().unwrap();
        if what == "linked" {
            r.engine.link_playlist(&list).await.unwrap();
        } else {
            let end = match what {
                "radio" => EndBehaviour::Radio,
                _ => EndBehaviour::Fallback(list),
            };
            r.engine
                .edit_queue(|q| q.set_end_behaviour(None, end))
                .unwrap();
        }
        r.sent().await;
        r
    }
}

#[tokio::test]
async fn play_goes_on_with_what_could_not_be_loaded_when_the_timer_ended() {
    for (what, first) in FOLLOWERS {
        let mut r = Rig::before(what).await;
        r.sleep(SleepAfter::EndOfSong, false);
        r.end_song().await;
        r.net.offline.store(false, SeqCst);
        assert!(!starts(&r.sent().await), "{what}: silent until Play");
        r.engine.resume();
        assert!(starts(&r.sent().await), "{what}");
        assert_eq!(r.title(), first, "{what}");
    }
}

#[tokio::test]
async fn play_while_still_offline_keeps_the_place() {
    for (what, first) in FOLLOWERS {
        let mut r = Rig::before(what).await;
        r.sleep(SleepAfter::EndOfSong, false);
        r.end_song().await;
        r.engine.resume();
        assert!(
            !starts(&r.sent().await),
            "{what}: the old song isn't repeated"
        );
        assert_eq!(r.engine.playback_state(), PlaybackState::Idle, "{what}");
        r.net.offline.store(false, SeqCst);
        r.engine.resume();
        r.sent().await;
        assert_eq!(r.title(), first, "{what}");
    }
}

#[tokio::test]
async fn the_place_is_kept_after_a_restart() {
    for (what, first) in FOLLOWERS {
        let r = Rig::before(what).await;
        r.sleep(SleepAfter::EndOfSong, false);
        r.end_song().await;
        r.net.offline.store(false, SeqCst);
        let reg = r.engine.registry().clone();
        let (engine, mut commands) = Engine::new(r.engine.env().clone(), reg);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(commands.0.try_recv().is_err(), "{what}: silent until Play");
        engine.resume();
        tokio::time::sleep(Duration::from_millis(150)).await;
        let q = engine.queue_snapshot();
        let now = q.entries.iter().find(|e| Some(e.id) == q.current).unwrap();
        assert_eq!(now.track.title, first, "{what}");
    }
}

#[tokio::test]
async fn a_stop_point_on_the_last_song_goes_on_the_same_way() {
    for (what, first) in FOLLOWERS {
        let mut r = Rig::before(what).await;
        let stop = QueuePoint::StopAfter(r.current());
        r.engine
            .edit_queue(|q| q.set_point(None, Some(stop)))
            .unwrap();
        r.end_song().await;
        r.net.offline.store(false, SeqCst);
        assert!(!starts(&r.sent().await), "{what}: silent until Play");
        r.engine.resume();
        r.sent().await;
        assert_eq!(r.title(), first, "{what}");
    }
}

#[tokio::test]
async fn pressing_play_twice_or_pausing_while_it_loads() {
    for pause in [false, true] {
        let mut r = Rig::before("linked").await;
        r.sleep(SleepAfter::EndOfSong, false);
        r.end_song().await;
        r.net.offline.store(false, SeqCst);
        r.net.held.store(true, SeqCst);
        r.engine.resume();
        r.net.until_waiting().await;
        r.engine.resume();
        if pause {
            r.engine.pause();
        }
        r.net.release();
        assert_eq!(starts(&r.sent().await), !pause);
        assert_eq!(r.title(), "list1", "not two songs further");
    }
}

#[tokio::test]
async fn a_song_chosen_while_it_loads_wins() {
    let mut r = Rig::before("linked").await;
    r.sleep(SleepAfter::EndOfSong, false);
    r.end_song().await;
    r.net.offline.store(false, SeqCst);
    r.net.held.store(true, SeqCst);
    r.engine.resume();
    r.net.until_waiting().await;
    let a = r.current();
    let engine = r.engine.clone();
    let chosen = tokio::spawn(async move { engine.play_entry(a, 0).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    r.net.release();
    chosen.await.unwrap().unwrap();
    r.sent().await;
    assert_eq!(r.title(), "a");
}

#[tokio::test]
async fn with_nothing_to_follow_play_repeats_the_last_song() {
    let mut r = Rig::playing(&["a"]).await;
    r.sleep(SleepAfter::EndOfSong, false);
    r.end_song().await;
    r.sent().await;
    r.engine.resume();
    assert!(starts(&r.sent().await));
    assert_eq!(r.title(), "a");
}

/// The same song was started again: what is still said about the first time is not where
/// it is now.
#[tokio::test]
async fn a_late_position_from_an_earlier_load_does_not_start_the_fade() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.engine.play_entry(r.current(), 0).await.unwrap();
    r.report(PlaybackState::Playing).await;
    r.sleep(SleepAfter::EndOfSong, true);
    let entry = r.current();
    let late = |load, seq, event| PlayerReport { load, seq, event };
    let length = PlayerEvent::Duration {
        entry,
        duration_ms: 100_000,
    };
    r.engine.on_player_report(late(2, 1, length)).await.unwrap();
    let at = |position_ms| PlayerEvent::Position {
        entry,
        position_ms,
        sampled_at_unix_ms: 0,
    };
    r.engine
        .on_player_report(late(1, 9, at(95_000)))
        .await
        .unwrap();
    assert!(volumes(&r.sent().await).is_empty());
    // The same from the song playing now does.
    r.engine
        .on_player_report(late(2, 2, at(95_000)))
        .await
        .unwrap();
    assert!(!volumes(&r.sent().await).is_empty());
}

#[tokio::test]
async fn an_ended_timer_cannot_restore_volume_during_the_replacement_fade() {
    let mut r = Rig::playing(&["a", "b"]).await;
    r.sleep(SOON, false);
    r.ended(1).await;

    r.sleep(SleepAfter::EndOfSong, true);
    r.report(PlaybackState::Paused).await;
    let entry = r.current();
    r.engine
        .on_player_event(PlayerEvent::Duration {
            entry,
            duration_ms: 60_000,
        })
        .await
        .unwrap();
    r.at(58_000).await;
    let initial = volumes(&r.sent().await);
    assert!(initial.iter().any(|&v| v > 0.0 && v < 1.0), "{initial:?}");

    tokio::time::sleep(Duration::from_millis(550)).await;
    assert!(r.engine.sleep_timer().borrow().timer.is_some());
    assert!(!volumes(&r.sent().await).contains(&1.0));
}
