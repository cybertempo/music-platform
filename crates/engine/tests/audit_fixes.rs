//! Playback bugs found by the 22 Dec 2026 audit, each pinned by a test.
#![allow(clippy::unwrap_used, dead_code)]
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, PlayerCommands, Registry};

/// The song "slow" stays loading until this gets permits. A sleep instead would
/// race the test on Windows, where short sleeps can take 15 ms longer.
static SLOW: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(0);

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
        if t.local() == "slow" {
            drop(SLOW.acquire().await.unwrap());
        } else if t.local().starts_with('s') {
            tokio::time::sleep(Duration::from_millis(20)).await;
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
        data_dir: "/tmp/d".into(),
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
    engine
        .queue_snapshot()
        .entries
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .track
        .title
        .clone()
}
fn tid(s: &str) -> TrackId {
    format!("fake:{s}").parse().unwrap()
}
async fn settle(c: &mut PlayerCommands, ms: u64) -> Vec<PlayerCommand> {
    tokio::time::sleep(Duration::from_millis(ms)).await;
    let mut v = vec![];
    while let Ok(x) = c.0.try_recv() {
        if !matches!(
            x,
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload
        ) {
            v.push(x)
        }
    }
    v
}
fn current_title(e: &Engine) -> String {
    let s = e.queue_snapshot();
    format!(
        "{:?}",
        s.entries
            .iter()
            .find(|x| Some(x.id) == s.current)
            .map(|x| x.track.title.clone())
    )
}
fn names(e: &Engine, v: &[PlayerCommand]) -> Vec<String> {
    v.iter()
        .map(|c| match c {
            PlayerCommand::Load {
                entry, autoplay, ..
            } => format!(
                "Load({}, autoplay={autoplay})",
                e.queue_snapshot()
                    .entries
                    .iter()
                    .find(|x| x.id == *entry)
                    .map(|x| x.track.title.clone())
                    .unwrap_or("gone".into())
            ),
            o => format!("{o:?}").chars().take(30).collect(),
        })
        .collect()
}

/// H1: with something playing, tapping row 5 of another collection plays row 5,
/// every time (the first row used to win about half the time).
#[tokio::test(flavor = "multi_thread")]
async fn tapping_a_row_in_another_collection_plays_that_row() {
    for _ in 0..40 {
        let (e, mut c, _) = engine(false);
        e.play_tracks(&[tid("a"), tid("b")], 0).await.unwrap();
        settle(&mut c, 2).await;
        e.play_tracks(&[tid("s1"), tid("s2"), tid("s3"), tid("s4"), tid("s5")], 4)
            .await
            .unwrap();
        settle(&mut c, 60).await;
        assert_eq!(current_title(&e), "Some(\"s5\")");
    }
}

/// M5: shuffle stays on for a newly played album, with the tapped song first.
#[tokio::test(flavor = "multi_thread")]
async fn shuffle_applies_to_a_new_collection_with_the_tapped_song_first() {
    let (e, mut c, _) = engine(false);
    e.play_tracks(&[tid("a"), tid("b")], 0).await.unwrap();
    settle(&mut c, 10).await;
    e.set_shuffle(true, 42);
    let n: Vec<_> = (0..12).map(|i| tid(&format!("n{i:02}"))).collect();
    e.play_tracks(&n, 3).await.unwrap();
    settle(&mut c, 30).await;
    let s = e.queue_snapshot();
    let order: Vec<_> = s.entries.iter().map(|x| x.track.title.clone()).collect();
    assert!(s.shuffled);
    assert_eq!(current_title(&e), "Some(\"n03\")");
    let after: Vec<_> = order
        .iter()
        .skip_while(|t| *t != "n03")
        .skip(1)
        .cloned()
        .collect();
    let sorted = {
        let mut v = after.clone();
        v.sort();
        v
    };
    assert_ne!(after, sorted, "the rest should be shuffled: {order:?}");
}

/// M3: Pause while a song is still loading holds; it loads paused.
#[tokio::test(flavor = "multi_thread")]
async fn pause_while_loading_is_kept() {
    let (e, mut c, _) = engine(false);
    let ids = e.enqueue(vec![track("a"), track("slow")]);
    e.play_entry(ids[0], 0).await.unwrap();
    settle(&mut c, 5).await;
    let e2 = e.clone();
    let i = ids[1];
    let h = tokio::spawn(async move { e2.play_entry(i, 0).await });
    // Choosing it pauses the old song, so from here on it is loading.
    assert!(matches!(next_load(&mut c).await, PlayerCommand::Pause));
    e.pause();
    SLOW.add_permits(1);
    h.await.unwrap().unwrap();
    let cmds = settle(&mut c, 20).await;
    let load = cmds
        .iter()
        .find_map(|x| match x {
            PlayerCommand::Load {
                entry, autoplay, ..
            } if *entry == ids[1] => Some(*autoplay),
            _ => None,
        })
        .expect("the slow song still loads");
    assert!(!load, "it must load paused: {:?}", names(&e, &cmds));
    // Play then starts it.
    e.resume();
    assert!(matches!(next_load(&mut c).await, PlayerCommand::Play));
}

/// M1: the old song is paused as soon as another is chosen, so it can't keep
/// playing under the new title or after the new one fails.
#[tokio::test(flavor = "multi_thread")]
async fn choosing_another_song_pauses_the_old_one_first() {
    let (e, mut c, _) = engine(false);
    let ids = e.enqueue(vec![track("a"), track("bad1")]);
    e.play_entry(ids[0], 0).await.unwrap();
    settle(&mut c, 5).await;
    let _ = e.play_entry(ids[1], 0).await;
    let cmds = settle(&mut c, 20).await;
    assert!(
        matches!(cmds.first(), Some(PlayerCommand::Pause)),
        "{:?}",
        names(&e, &cmds)
    );
    assert_eq!(e.playback_state(), PlaybackState::Error);
}

/// M2: an unplayable song in the queue is skipped, and the queue goes on.
#[tokio::test(flavor = "multi_thread")]
async fn an_unplayable_song_is_skipped_when_the_queue_moves_on() {
    let (e, mut c, _) = engine(false);
    let ids = e.enqueue(vec![track("a"), track("bad1"), track("z")]);
    e.play_entry(ids[0], 0).await.unwrap();
    settle(&mut c, 5).await;
    e.on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    let cmds = settle(&mut c, 30).await;
    assert!(
        cmds.iter()
            .any(|x| matches!(x, PlayerCommand::Load { entry, .. } if *entry == ids[2])),
        "{:?}",
        names(&e, &cmds)
    );
    assert_eq!(current_title(&e), "Some(\"z\")");
}

/// M2: a run of unplayable songs stops after a few instead of draining the queue.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_unplayable_songs_stops_after_a_few() {
    let (e, mut c, _) = engine(false);
    let mut list = vec![track("a")];
    list.extend((0..6).map(|i| track(&format!("bad{i}"))));
    list.push(track("z"));
    let ids = e.enqueue(list);
    e.play_entry(ids[0], 0).await.unwrap();
    settle(&mut c, 5).await;
    let _ = e
        .on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await;
    settle(&mut c, 30).await;
    assert_ne!(current_title(&e), "Some(\"z\")");
    assert_eq!(e.playback_state(), PlaybackState::Error);
}
