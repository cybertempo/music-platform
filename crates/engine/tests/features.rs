//! Any feature can be turned off without breaking the rest.
#![allow(clippy::unwrap_used)]
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{EndBehaviour, Engine, PlayerCommands, Registry};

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

struct Source(SourceId);

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.0
    }
    fn display_name(&self) -> &str {
        "Fake"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: true,
            radio: true,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        Ok(track(id.local()))
    }
    async fn search(&self, _: &SearchQuery) -> Result<Page<SearchItem>> {
        Ok(Page {
            items: vec![SearchItem::Track(track("found"))],
            next: None,
        })
    }
    async fn home(&self) -> Result<Vec<Shelf>> {
        Ok(vec![Shelf {
            id: "charts".into(),
            title: "Charts".into(),
            items: vec![SearchItem::Track(track("hit"))],
        }])
    }
    async fn radio(&self, _: &TrackId, _: Option<&Continuation>) -> Result<Page<Track>> {
        Ok(Page {
            items: vec![track("similar")],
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

fn open(dir: &Path, off: Option<Feature>) -> (Engine, PlayerCommands) {
    // Every feature on, whatever this build ships, so each test turns off just one.
    let features = Feature::ALL.iter().copied().collect::<Features>();
    let features = match off {
        Some(f) => features.without(f),
        None => features,
    };
    let reg = Registry::new()
        .with_features(features)
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(Arc::new(Source(SourceId::new("fake").unwrap())))
        .unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("music"),
        library_dirs: vec![],
    };
    Engine::new(env, reg)
}

fn query() -> SearchQuery {
    SearchQuery {
        text: "x".into(),
        kind: SearchKind::Tracks,
        continuation: None,
    }
}

/// Search, play, skip and finish the queue with each feature off in turn.
#[tokio::test]
async fn the_app_still_searches_and_plays_with_any_feature_off() {
    for f in Feature::ALL {
        let dir = tempfile::tempdir().unwrap();
        let (e, mut cmds) = open(dir.path(), Some(*f));
        let found = e.search(&query(), None).await;
        assert!(found[0].result.is_ok(), "search with {f:?} off");
        e.play_tracks(&[track("a").id, track("b").id], 0)
            .await
            .unwrap();
        e.next().await.unwrap();
        let mut loads = 0;
        while let Ok(c) = cmds.0.try_recv() {
            loads += usize::from(matches!(c, PlayerCommand::Load { .. }));
        }
        assert_eq!(loads, 2, "playing with {f:?} off");
        e.home().await;
        e.next().await.unwrap();
    }
}

#[tokio::test]
async fn radio_off_ends_at_the_last_song_without_an_error() {
    for (off, expected) in [(None, 2), (Some(Feature::Radio), 1)] {
        let dir = tempfile::tempdir().unwrap();
        let (e, _cmds) = open(dir.path(), off);
        e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
            .unwrap();
        e.play_tracks(&[track("a").id], 0).await.unwrap();
        e.next().await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(e.queue_snapshot().entries.len(), expected);
    }
}

#[tokio::test]
async fn home_suggestions_off_leaves_online_rows_out() {
    let dir = tempfile::tempdir().unwrap();
    let (e, _cmds) = open(dir.path(), None);
    assert!(e.home().await.shelves.iter().any(|s| s.id == "charts"));
    let dir = tempfile::tempdir().unwrap();
    let (e, _cmds) = open(dir.path(), Some(Feature::HomeSuggestions));
    assert!(e.home().await.shelves.iter().all(|s| s.id != "charts"));
}

#[tokio::test]
async fn downloads_off_refuses_new_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (e, _cmds) = open(dir.path(), Some(Feature::Downloads));
    let r = e.save(&track("a").id).await;
    assert!(matches!(r, Err(Error::Unsupported { .. })), "{r:?}");
}

#[tokio::test]
async fn resume_off_starts_with_an_empty_queue() {
    let dir = tempfile::tempdir().unwrap();
    {
        let (e, _cmds) = open(dir.path(), None);
        e.enqueue(vec![track("a")]);
    }
    {
        let (e, _cmds) = open(dir.path(), None);
        assert_eq!(e.queue_snapshot().entries.len(), 1);
    }
    let (e, _cmds) = open(dir.path(), Some(Feature::ResumeQueue));
    assert!(e.queue_snapshot().entries.is_empty());
}
