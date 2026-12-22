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
