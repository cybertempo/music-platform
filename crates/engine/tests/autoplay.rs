//! Radio top-up, fallback playlists and gapless preload.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{EndBehaviour, Engine, EntryOrigin, PlayerCommands, Registry, RepeatMode};

struct Resolver;

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, t: &TrackId) -> bool {
        t.source().as_str() == "fake"
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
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

/// Radio returns `r1..r3` then (with the continuation) `r4..r5`, plus the seed
/// itself, which the engine must skip. Playlist `fake:pl` has two pages.
struct Source {
    id: SourceId,
    radio_calls: AtomicU32,
    radio: bool,
}

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.id
    }
    fn display_name(&self) -> &str {
        "Fake"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            radio: self.radio,
            playlists: true,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        Ok(track(id.local()))
    }
    async fn radio(&self, seed: &TrackId, next: Option<&Continuation>) -> Result<Page<Track>> {
        self.radio_calls.fetch_add(1, Ordering::SeqCst);
        Ok(match next {
            None => Page {
                items: vec![track(seed.local()), track("r1"), track("r2"), track("r3")],
                next: Some(Continuation("p2".into())),
            },
            Some(_) => Page {
                items: vec![track("r4"), track("r5")],
                next: None,
            },
        })
    }
    async fn playlist_tracks(
        &self,
        _: &PlaylistId,
        next: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        Ok(match next {
            None => Page {
                items: vec![track("f1")],
                next: Some(Continuation("2".into())),
            },
            Some(_) => Page {
                items: vec![track("f2")],
                next: None,
            },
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
        cache_dir: "/tmp/c".into(),
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    }
}

fn engine(radio: bool) -> (Engine, PlayerCommands, Arc<Source>) {
    let source = Arc::new(Source {
        id: SourceId::new("fake").unwrap(),
        radio_calls: AtomicU32::new(0),
        radio,
    });
    let reg = Registry::new()
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(source.clone())
        .unwrap();
    let lib = music_engine::Library::open_in_memory("test").unwrap();
    let (e, c) = Engine::with_library(env(), reg, lib);
    (e, c, source)
}

/// The next command, with a timeout so a missing one fails instead of hanging.
async fn recv(cmds: &mut PlayerCommands) -> PlayerCommand {
    tokio::time::timeout(Duration::from_secs(5), cmds.0.recv())
        .await
        .expect("no player command")
        .unwrap()
}

/// The next command that isn't gapless preload traffic.
async fn next_load(cmds: &mut PlayerCommands) -> PlayerCommand {
    loop {
        match recv(cmds).await {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload => continue,
            other => return other,
        }
    }
}

fn loaded(cmd: PlayerCommand) -> QueueEntryId {
    match cmd {
        PlayerCommand::Load { entry, .. } => entry,
        other => panic!("expected Load, got {other:?}"),
    }
}

fn title_of(engine: &Engine, id: QueueEntryId) -> String {
    let s = engine.queue_snapshot();
    s.entries
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .track
        .title
        .clone()
}

async fn wait_for(engine: &Engine, ok: impl Fn(&music_engine::QueueSnapshot) -> bool) {
    for _ in 0..500 {
        if ok(&engine.queue_snapshot()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("queue never reached the expected state");
}

#[tokio::test]
async fn radio_tops_up_ahead_and_plays_on() {
    let (engine, mut cmds, source) = engine(true);
    engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(next_load(&mut cmds).await), ids[0]);

    // Radio is fetched in the background before the queue runs out; the seed
    // itself isn't added again.
    wait_for(&engine, |s| s.entries.len() == 4).await;
    let s = engine.queue_snapshot();
    let radio: Vec<_> = s.entries[1..].iter().collect();
    assert!(radio.iter().all(|e| e.origin == EntryOrigin::Radio));
    assert_eq!(
        radio
            .iter()
            .map(|e| e.track.title.as_str())
            .collect::<Vec<_>>(),
        ["r1", "r2", "r3"]
    );
    let reason = radio[0].reason.as_ref().unwrap();
    assert_eq!(
        (reason.code.as_str(), reason.text.as_str()),
        ("radio", "Radio from a")
    );

    // The first radio track is preloaded for a gapless handoff.
    loop {
        if let PlayerCommand::Preload { entry, .. } = recv(&mut cmds).await {
            assert_eq!(entry, s.entries[1].id);
            break;
        }
    }

    // Playing through: the continuation is used, not a fresh radio.
    for want in ["r1", "r2"] {
        let cur = engine.queue_snapshot().current.unwrap();
        engine
            .on_player_event(PlayerEvent::Ended { entry: cur })
            .await
            .unwrap();
        assert_eq!(title_of(&engine, loaded(next_load(&mut cmds).await)), want);
    }
    wait_for(&engine, |s| s.entries.len() == 6).await;
    assert_eq!(source.radio_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn radio_at_the_end_of_the_queue_is_fetched_before_stopping() {
    let (engine, mut cmds, _source) = engine(true);
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(next_load(&mut cmds).await), ids[0]);
    // Radio switched on while the last track plays, then it ends straight away.
    engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    assert_eq!(title_of(&engine, loaded(next_load(&mut cmds).await)), "r1");
}

#[tokio::test]
async fn radio_that_cannot_run_warns_and_stops() {
    let (engine, mut cmds, _source) = engine(false);
    let mut events = engine.subscribe();
    engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(next_load(&mut cmds).await), ids[0]);
    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    assert_eq!(next_load(&mut cmds).await, PlayerCommand::Stop);
    let mut warned = false;
    while let music_engine::bus::Received::Event(e) =
        tokio::time::timeout(Duration::from_millis(200), events.recv())
            .await
            .unwrap_or(music_engine::bus::Received::Closed)
    {
        if let EngineEvent::Warning { message } = &e.event {
            warned |= message.starts_with("Radio couldn't continue");
        }
    }
    assert!(warned, "the listener is told why playback stopped");
}

#[tokio::test]
async fn fallback_playlist_plays_once_then_stops() {
    let (engine, mut cmds, _source) = engine(true);
    let pl: PlaylistId = "fake:pl".parse().unwrap();
    engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Fallback(pl)))
        .unwrap();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(next_load(&mut cmds).await), ids[0]);

    let mut played = vec![];
    let mut cur = ids[0];
    loop {
        engine
            .on_player_event(PlayerEvent::Ended { entry: cur })
            .await
            .unwrap();
        match next_load(&mut cmds).await {
            PlayerCommand::Load { entry, .. } => {
                played.push(title_of(&engine, entry));
                cur = entry;
            }
            PlayerCommand::Stop => break,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(
        played,
        ["f1", "f2"],
        "both pages, then stop instead of looping"
    );
    let s = engine.queue_snapshot();
    assert!(
        s.entries[1..]
            .iter()
            .all(|e| e.origin == EntryOrigin::Fallback)
    );
}

#[tokio::test]
async fn preload_follows_the_plan() {
    let (engine, mut cmds, _source) = engine(true);
    let ids = engine.enqueue(vec![track("a"), track("b"), track("c")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(recv(&mut cmds).await), ids[0]);
    let preloaded = |c: PlayerCommand| match c {
        PlayerCommand::Preload {
            entry,
            location: StreamLocation::Remote { .. },
        } => entry,
        other => panic!("expected Preload, got {other:?}"),
    };
    assert_eq!(preloaded(recv(&mut cmds).await), ids[1]);

    // Moving c up changes what plays next: the old preload is cleared first.
    engine
        .edit_queue(|q| q.move_entry(None, ids[2], 1))
        .unwrap();
    assert_eq!(recv(&mut cmds).await, PlayerCommand::ClearPreload);
    assert_eq!(preloaded(recv(&mut cmds).await), ids[2]);

    // The player moves on by itself: no Load, just the next preload.
    engine
        .on_player_event(PlayerEvent::AdvancedTo { entry: ids[2] })
        .await
        .unwrap();
    assert_eq!(engine.queue_snapshot().current, Some(ids[2]));
    assert_eq!(preloaded(recv(&mut cmds).await), ids[1]);

    // Repeat one: the same entry plays again, so nothing is preloaded.
    engine
        .edit_queue(|q| q.set_repeat(None, RepeatMode::One))
        .unwrap();
    assert_eq!(recv(&mut cmds).await, PlayerCommand::ClearPreload);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), cmds.0.recv())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn nothing_is_preloaded_before_playback_starts() {
    let (engine, mut cmds, _source) = engine(true);
    engine.enqueue(vec![track("a"), track("b")]);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), cmds.0.recv())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn radio_skips_blocked_tracks() {
    let (engine, mut cmds, _source) = engine(true);
    engine
        .library()
        .block(music_library::BlockTarget::Track(
            "fake:r2".parse().unwrap(),
        ))
        .unwrap();
    engine
        .edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    let ids = engine.enqueue(vec![track("a")]);
    engine.play_entry(ids[0], 0).await.unwrap();
    assert_eq!(loaded(next_load(&mut cmds).await), ids[0]);
    wait_for(&engine, |s| s.entries.len() == 3).await;
    let titles: Vec<_> = engine
        .queue_snapshot()
        .entries
        .iter()
        .map(|e| e.track.title.clone())
        .collect();
    assert_eq!(titles, ["a", "r1", "r3"]);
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
