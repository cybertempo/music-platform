//! Search across sources, play by ID, previous.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::time::Duration;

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

/// `good` finds `<query>-1`, `<query>-2` and one album; `down` is rate limited;
/// `nosearch` can't search at all.
struct Source {
    id: SourceId,
    search: bool,
    fails: bool,
}

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.id
    }
    fn display_name(&self) -> &str {
        self.id.as_str()
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: self.search,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        if id.local() == "missing" {
            return Err(Error::NotFound {
                what: "missing".into(),
            });
        }
        Ok(track(self.id.as_str(), id.local()))
    }
    async fn search(&self, q: &SearchQuery) -> Result<Page<SearchItem>> {
        if self.fails {
            return Err(Error::RateLimited {
                retry_after_ms: None,
            });
        }
        Ok(Page::last(vec![
            SearchItem::Track(track(self.id.as_str(), &format!("{}-1", q.text))),
            SearchItem::Track(track(self.id.as_str(), &format!("{}-2", q.text))),
            SearchItem::Album(Album {
                id: AlbumId::new(self.id.clone(), "al").unwrap(),
                title: "Album".into(),
                artists: vec![],
                year: None,
                artwork: vec![],
                track_count: None,
            }),
        ]))
    }
}

fn track(source: &str, n: &str) -> Track {
    Track {
        id: format!("{source}:{n}").parse().unwrap(),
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

fn source(id: &str, search: bool, fails: bool) -> Arc<Source> {
    Arc::new(Source {
        id: SourceId::new(id).unwrap(),
        search,
        fails,
    })
}

fn engine() -> (Engine, PlayerCommands) {
    let reg = Registry::new()
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(source("good", true, false))
        .unwrap()
        .with_source(source("down", true, true))
        .unwrap()
        .with_source(source("nosearch", false, false))
        .unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: "/tmp/d".into(),
        cache_dir: "/tmp/c".into(),
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    };
    let lib = music_engine::Library::open_in_memory("test").unwrap();
    Engine::with_library(env, reg, lib)
}

fn query(text: &str) -> SearchQuery {
    SearchQuery {
        text: text.into(),
        kind: SearchKind::Tracks,
        continuation: None,
    }
}

async fn next_load(cmds: &mut PlayerCommands) -> PlayerCommand {
    loop {
        let c = tokio::time::timeout(Duration::from_secs(5), cmds.0.recv())
            .await
            .expect("no player command")
            .unwrap();
        match c {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload => continue,
            other => return other,
        }
    }
}

fn loaded_title(e: &Engine, cmd: PlayerCommand) -> String {
    let PlayerCommand::Load { entry, .. } = cmd else {
        panic!("expected Load, got {cmd:?}");
    };
    let s = e.queue_snapshot();
    s.entries
        .iter()
        .find(|x| x.id == entry)
        .unwrap()
        .track
        .title
        .clone()
}

fn id(s: &str) -> TrackId {
    s.parse().unwrap()
}

#[tokio::test]
async fn search_asks_every_searchable_source_and_isolates_failures() {
    let (e, _c) = engine();
    let r = e.search(&query("q"), None).await;
    let ids: Vec<_> = r.iter().map(|r| r.source.as_str().to_owned()).collect();
    assert_eq!(
        ids,
        ["down", "good"],
        "stable registry order, searchable only"
    );
    assert!(matches!(r[0].result, Err(Error::RateLimited { .. })));
    assert_eq!(r[1].result.as_ref().unwrap().items.len(), 3);
    // Found tracks are remembered, so playing by ID doesn't need the source again.
    assert_eq!(
        e.library().track(&id("good:q-1")).unwrap().unwrap().title,
        "q-1"
    );
}

#[tokio::test]
async fn search_can_target_one_source() {
    let (e, _c) = engine();
    let only = SourceId::new("good").unwrap();
    let r = e.search(&query("q"), Some(&only)).await;
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].source, only);
}

#[tokio::test]
async fn play_tracks_replaces_queue_and_starts_at_index() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:a"), id("good:b"), id("good:c")], 1)
        .await
        .unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "b");
    assert_eq!(e.queue_snapshot().entries.len(), 3);

    // A second collection replaces the first.
    e.play_tracks(&[id("good:x")], 0).await.unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "x");
    assert_eq!(e.queue_snapshot().entries.len(), 1);
}

#[tokio::test]
async fn play_tracks_skips_tracks_it_cannot_find() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:missing"), id("good:b")], 0)
        .await
        .unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "b");
    assert_eq!(e.queue_snapshot().entries.len(), 1);

    let err = e.play_tracks(&[id("good:missing")], 0).await.unwrap_err();
    assert!(matches!(err, Error::NotFound { .. }));
    assert!(e.play_tracks(&[], 0).await.is_err());
}

#[tokio::test]
async fn previous_goes_back_early_and_restarts_later() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:a"), id("good:b")], 1)
        .await
        .unwrap();
    let PlayerCommand::Load { entry, .. } = next_load(&mut c).await else {
        panic!()
    };

    // 1 s in: back to "a".
    e.on_player_event(PlayerEvent::Position {
        entry,
        position_ms: 1_000,
        sampled_at_unix_ms: 0,
    })
    .await
    .unwrap();
    e.previous().await.unwrap();
    let back = next_load(&mut c).await;
    let PlayerCommand::Load { entry: a, .. } = back.clone() else {
        panic!()
    };
    assert_eq!(loaded_title(&e, back), "a");

    // 10 s into "a": restart it.
    e.on_player_event(PlayerEvent::Position {
        entry: a,
        position_ms: 10_000,
        sampled_at_unix_ms: 0,
    })
    .await
    .unwrap();
    e.previous().await.unwrap();
    assert!(matches!(
        next_load(&mut c).await,
        PlayerCommand::Seek { position_ms: 0 }
    ));
}
