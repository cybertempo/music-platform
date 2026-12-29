//! Reopening the app continues where the listener was: same queue, same song,
//! paused at the same spot, and Play starts there.
#![allow(clippy::unwrap_used)]
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, PlayerCommands, Registry};

struct Resolver;

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        if t.local() == "unattached" {
            return Err(Error::unsupported("not attached yet"));
        }
        if t.local() == "slow" {
            std::future::pending::<()>().await;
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

fn open(dir: &Path) -> (Engine, PlayerCommands) {
    let reg = Registry::new().with_resolver(Arc::new(Resolver)).unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("music"),
        library_dirs: vec![],
    };
    std::fs::create_dir_all(dir.join("data")).unwrap();
    Engine::new(env, reg)
}

/// The position of the last Load sent, preload traffic skipped.
fn last_load(cmds: &mut PlayerCommands) -> Option<(QueueEntryId, u64)> {
    let mut out = None;
    while let Ok(c) = cmds.0.try_recv() {
        if let PlayerCommand::Load {
            entry, start_ms, ..
        } = c
        {
            out = Some((entry, start_ms));
        }
    }
    out
}

async fn settle() {
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("resume-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[tokio::test]
async fn reopening_restores_the_queue_paused_and_play_starts_where_it_was() {
    let dir = tmp("restore");
    let second = {
        let (e, mut cmds) = open(&dir);
        let ids = e.enqueue(vec![track("a"), track("b"), track("c")]);
        e.play_entry(ids[1], 0).await.unwrap();
        last_load(&mut cmds);
        e.on_player_event(PlayerEvent::Position {
            entry: ids[1],
            position_ms: 42_000,
            sampled_at_unix_ms: 0,
        })
        .await
        .unwrap();
        e.on_player_event(PlayerEvent::State {
            entry: Some(ids[1]),
            state: PlaybackState::Paused,
        })
        .await
        .unwrap();
        ids[1]
    };

    let (e, mut cmds) = open(&dir);
    let snap = e.queue_snapshot();
    assert_eq!(snap.entries.len(), 3);
    assert_eq!(snap.current, Some(second));
    // Nothing plays by itself.
    assert_eq!(e.playback_state(), PlaybackState::Idle);
    assert_eq!(last_load(&mut cmds), None);

    e.resume();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(last_load(&mut cmds), Some((second, 42_000)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn picking_another_song_after_reopening_starts_it_from_the_top() {
    let dir = tmp("pick");
    {
        let (e, _cmds) = open(&dir);
        let ids = e.enqueue(vec![track("a"), track("b")]);
        e.play_entry(ids[0], 0).await.unwrap();
        e.on_player_event(PlayerEvent::Position {
            entry: ids[0],
            position_ms: 30_000,
            sampled_at_unix_ms: 0,
        })
        .await
        .unwrap();
    }
    let (e, mut cmds) = open(&dir);
    let other = e.queue_snapshot().entries[1].id;
    e.play_entry(other, 0).await.unwrap();
    assert_eq!(last_load(&mut cmds), Some((other, 0)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_unreadable_saved_queue_is_ignored() {
    let dir = tmp("bad");
    {
        let (e, _cmds) = open(&dir);
        e.library()
            .set_setting(music_engine::SESSION_KEY, &"not a session")
            .unwrap();
    }
    let (e, _cmds) = open(&dir);
    assert!(e.queue_snapshot().entries.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The player reports states with no entry while empty (media_kit says
/// "buffering" at start-up); Play must still load the saved song.
#[tokio::test]
async fn play_after_reopening_loads_even_if_the_empty_player_reported_a_state() {
    let dir = tmp("state");
    let current = {
        let (e, _cmds) = open(&dir);
        let ids = e.enqueue(vec![track("a"), track("b")]);
        e.play_entry(ids[0], 0).await.unwrap();
        ids[0]
    };
    let (e, mut cmds) = open(&dir);
    for state in [PlaybackState::Buffering, PlaybackState::Paused] {
        e.on_player_event(PlayerEvent::State { entry: None, state })
            .await
            .unwrap();
    }
    e.resume();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(last_load(&mut cmds).map(|(id, _)| id), Some(current));
    let _ = std::fs::remove_dir_all(&dir);
}

/// After the queue ends, Play loads the last song again instead of poking an
/// empty player (which also reports a state with no entry).
#[tokio::test]
async fn play_after_the_queue_ended_loads_the_current_song() {
    let dir = tmp("ended");
    let (e, mut cmds) = open(&dir);
    let ids = e.enqueue(vec![track("a")]);
    e.play_entry(ids[0], 0).await.unwrap();
    e.on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    e.on_player_event(PlayerEvent::State {
        entry: None,
        state: PlaybackState::Paused,
    })
    .await
    .unwrap();
    last_load(&mut cmds);
    let current = e
        .queue_snapshot()
        .current
        .expect("the last song stays current");
    e.resume();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(last_load(&mut cmds).map(|(id, _)| id), Some(current));
    let _ = std::fs::remove_dir_all(&dir);
}

fn position(entry: QueueEntryId, position_ms: u64, at: u64) -> PlayerEvent {
    PlayerEvent::Position {
        entry,
        position_ms,
        sampled_at_unix_ms: at,
    }
}

#[tokio::test]
async fn reopening_right_after_a_choice_brings_back_that_song() {
    let dir = tmp("choice");
    let ids = {
        let (e, mut cmds) = open(&dir);
        let ids = e.enqueue(vec![track("a"), track("b"), track("slow")]);
        e.play_entry(ids[0], 0).await.unwrap();
        e.on_player_event(position(ids[0], 42_000, 0))
            .await
            .unwrap();
        e.play_entry(ids[1], 0).await.unwrap();
        assert_eq!(last_load(&mut cmds), Some((ids[1], 0)));
        ids
    };
    {
        let (e, mut cmds) = open(&dir);
        assert_eq!(e.queue_snapshot().current, Some(ids[1]));
        e.resume();
        settle().await;
        assert_eq!(last_load(&mut cmds), Some((ids[1], 0)), "from its start");
        // Also while the song is still being looked up.
        let chosen = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            e.play_entry(ids[2], 0),
        );
        assert!(chosen.await.is_err(), "still looking");
    }
    let (e, _cmds) = open(&dir);
    assert_eq!(e.queue_snapshot().current, Some(ids[2]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_saved_queue_is_the_newest_one_after_many_changes_at_once() {
    let dir = tmp("newest");
    let (e, _cmds) = open(&dir);
    let ids = e.enqueue((0..40).map(|i| track(&format!("t{i}"))).collect());
    let jobs: Vec<_> = ids[1..]
        .chunks(10)
        .map(|part| {
            let (e, part) = (e.clone(), part.to_vec());
            std::thread::spawn(move || {
                for id in part {
                    e.edit_queue(|q| q.remove(None, id)).unwrap();
                }
            })
        })
        .collect();
    for j in jobs {
        j.join().unwrap();
    }
    let (again, _cmds) = open(&dir);
    assert_eq!(again.queue_snapshot().entries.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn only_music_that_was_heard_counts_as_a_listen() {
    let dir = tmp("heard");
    let (e, _cmds) = open(&dir);
    let state = |entry, state| PlayerEvent::State {
        entry: Some(entry),
        state,
    };
    let listens = |e: &Engine| e.library().history(None, 10).unwrap();
    let id = e.enqueue(vec![track("a")])[0];
    e.play_entry(id, 0).await.unwrap();
    e.on_player_event(state(id, PlaybackState::Playing))
        .await
        .unwrap();

    // 10 s of play, then a seek the engine was told about, and one it wasn't.
    e.on_player_event(position(id, 0, 1_000_000)).await.unwrap();
    e.on_player_event(position(id, 10_000, 1_010_000))
        .await
        .unwrap();
    e.seek(100_000);
    e.on_player_event(position(id, 100_000, 1_010_500))
        .await
        .unwrap();
    e.on_player_event(position(id, 200_000, 1_011_500))
        .await
        .unwrap();
    // Back again, and a seek during a long pause.
    e.on_player_event(position(id, 5_000, 1_012_500))
        .await
        .unwrap();
    e.on_player_event(state(id, PlaybackState::Paused))
        .await
        .unwrap();
    e.on_player_event(position(id, 90_000, 1_100_000))
        .await
        .unwrap();
    e.on_player_event(state(id, PlaybackState::Playing))
        .await
        .unwrap();
    assert!(listens(&e).is_empty());

    // The rest of 30 s, in small steps. Counted once.
    for s in 0..60 {
        e.on_player_event(position(id, 90_000 + s * 1_000, 1_200_000 + s * 1_000))
            .await
            .unwrap();
    }
    let h = listens(&e);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].event.played_ms, 30_000);

    // Playing it again is another listen, and starts from nothing.
    e.play_entry(id, 60_000).await.unwrap();
    e.on_player_event(state(id, PlaybackState::Playing))
        .await
        .unwrap();
    for s in 0..30 {
        e.on_player_event(position(id, 60_000 + s * 1_000, 1_300_000 + s * 1_000))
            .await
            .unwrap();
    }
    assert_eq!(listens(&e).len(), 1, "29 s, from a later start");
    e.on_player_event(position(id, 90_000, 1_330_000))
        .await
        .unwrap();
    assert_eq!(listens(&e).len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn removing_the_paused_song_leaves_the_next_one_paused() {
    let dir = tmp("removepaused");
    let (e, mut c) = open(&dir);
    let ids = e.enqueue(vec![track("a"), track("b")]);
    e.play_entry(ids[0], 0).await.unwrap();
    last_load(&mut c);
    e.pause();
    e.on_player_event(PlayerEvent::State {
        entry: Some(ids[0]),
        state: PlaybackState::Paused,
    })
    .await
    .unwrap();
    e.edit_queue(|q| q.remove(None, ids[0])).unwrap();
    settle().await;
    let mut loads = vec![];
    while let Ok(cmd) = c.0.try_recv() {
        if let PlayerCommand::Load {
            entry, autoplay, ..
        } = cmd
        {
            loads.push((entry, autoplay));
        }
    }
    assert_eq!(loads, [(ids[1], false)]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Swiped away while it played, or paused: the phone may end the app without a word. The
/// app saves when its window goes out of sight.
#[tokio::test]
async fn the_place_survives_the_app_being_closed_while_playing_or_paused() {
    for last in [PlaybackState::Playing, PlaybackState::Paused] {
        let dir = tmp(&format!("swiped-{last:?}"));
        let id = {
            let (e, _cmds) = open(&dir);
            let id = e.enqueue(vec![track("a")])[0];
            e.play_entry(id, 0).await.unwrap();
            // The second is too close to the first to be saved by itself.
            for ms in [40_000, 47_000] {
                e.on_player_event(position(id, ms, 0)).await.unwrap();
            }
            e.on_player_event(PlayerEvent::State {
                entry: Some(id),
                state: last,
            })
            .await
            .unwrap();
            assert_eq!(e.playback_position_ms(), 47_000);
            e.save_session();
            id
        };
        let (e, mut cmds) = open(&dir);
        assert_eq!(e.playback_position_ms(), 47_000, "{last:?}");
        e.resume();
        assert_eq!(e.playback_position_ms(), 47_000, "while it loads");
        settle().await;
        assert_eq!(last_load(&mut cmds), Some((id, 47_000)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// "Unsupported" is for features that don't exist yet.
#[tokio::test]
async fn a_song_nothing_can_look_up_is_a_fault_and_keeps_its_place() {
    let dir = tmp("unattached");
    let (e, _cmds) = open(&dir);
    let id = e.enqueue(vec![track("unattached")])[0];
    let error = e.play_entry(id, 30_000).await.unwrap_err();
    assert!(matches!(error, Error::Internal { .. }), "{error:?}");
    assert_eq!(e.playback_state(), PlaybackState::Error);
    assert_eq!(e.playback_position_ms(), 30_000);
    let _ = std::fs::remove_dir_all(&dir);
}
