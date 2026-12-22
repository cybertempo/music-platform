#![allow(clippy::unwrap_used)]
use std::sync::Arc;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, Registry};

/// Counts resolves per track, so a background preload of another track can't shift
/// the numbers this test checks.
struct CountingResolver(std::sync::Mutex<std::collections::HashMap<String, u32>>);

#[async_trait]
impl StreamResolver for CountingResolver {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, t: &TrackId) -> bool {
        t.source().as_str() == "fake"
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        let n = {
            let mut m = self.0.lock().unwrap();
            let n = m.entry(t.local().to_owned()).or_insert(0);
            *n += 1;
            *n
        };
        Ok(ResolvedStream {
            url: format!("https://example.invalid/{}/{n}", t.local()),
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

/// The next command that isn't gapless preload traffic.
async fn next_load(cmds: &mut music_engine::PlayerCommands) -> PlayerCommand {
    loop {
        match cmds.0.recv().await.unwrap() {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload => continue,
            other => return other,
        }
    }
}

fn url_of(cmd: PlayerCommand) -> (QueueEntryId, String, u64) {
    match cmd {
        PlayerCommand::Load {
            entry,
            location: StreamLocation::Remote { stream },
            start_ms,
            ..
        } => (entry, stream.url, start_ms),
        other => panic!("expected Load, got {other:?}"),
    }
}

#[tokio::test]
async fn play_reresolve_on_forbidden_then_advance() {
    let resolver = Arc::new(CountingResolver(Default::default()));
    let reg = Registry::new().with_resolver(resolver.clone()).unwrap();
    let (engine, mut cmds) = Engine::new(env(), reg);
    let ids = engine.enqueue(vec![track("a"), track("b")]);

    engine.play_entry(ids[0], 0).await.unwrap();
    let (e, url, _) = url_of(next_load(&mut cmds).await);
    assert_eq!((e, url.as_str()), (ids[0], "https://example.invalid/a/1"));

    // Player reports position, then the URL expires mid-track.
    engine
        .on_player_event(PlayerEvent::Position {
            entry: ids[0],
            position_ms: 42_000,
            sampled_at_unix_ms: 0,
        })
        .await
        .unwrap();
    engine
        .on_player_event(PlayerEvent::Error {
            entry: Some(ids[0]),
            kind: PlayerErrorKind::Forbidden,
            message: "403".into(),
        })
        .await
        .unwrap();
    let (e, url, start) = url_of(next_load(&mut cmds).await);
    assert_eq!(
        (e, url.as_str(), start),
        (ids[0], "https://example.invalid/a/2", 42_000)
    );

    // A late event for another entry is ignored; Ended advances to b.
    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[1] })
        .await
        .unwrap();
    while let Ok(c) = cmds.0.try_recv() {
        assert!(
            matches!(
                c,
                PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload
            ),
            "late event caused {c:?}"
        );
    }
    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[0] })
        .await
        .unwrap();
    let (e, _, _) = url_of(next_load(&mut cmds).await);
    assert_eq!(e, ids[1]);

    // End of queue stops the player.
    engine
        .on_player_event(PlayerEvent::Ended { entry: ids[1] })
        .await
        .unwrap();
    assert_eq!(next_load(&mut cmds).await, PlayerCommand::Stop);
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
