//! Descriptions against the real YouTube Music. Run by hand, with your own if you like:
//! `MOMENTS="chill rap|old Tamil songs" cargo test -p music-engine --test moment_live -- --ignored --nocapture`
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::time::Instant;

use music_core::*;
use music_engine::{Engine, Library, MomentKind, Registry};
use music_recommend::moment::EXAMPLES;
use source_ytmusic::YtMusicSource;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the network"]
async fn descriptions_and_picks() {
    let dir = tempfile::tempdir().unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("d".into()),
        device_name: "d".into(),
        data_dir: dir.path().into(),
        cache_dir: dir.path().join("cache"),
        music_root: dir.path().into(),
        library_dirs: vec![],
    };
    let source = YtMusicSource::new(dir.path().join("rp")).unwrap();
    let reg = Registry::new().with_source(Arc::new(source)).unwrap();
    let (e, _cmds) = Engine::with_library(env, reg, Library::open_in_memory("d").unwrap());
    e.set_taste_languages(vec!["ml".into(), "en".into()])
        .unwrap();

    let own = std::env::var("MOMENTS").unwrap_or_default();
    let texts: Vec<&str> = if own.is_empty() {
        EXAMPLES.to_vec()
    } else {
        own.split('|').collect()
    };
    let show = |n: usize| {
        for t in e.queue_snapshot().entries.iter().take(n) {
            println!("   {} · {}", t.track.title, t.track.artist_line());
        }
    };
    for text in texts {
        let start = Instant::now();
        // Nothing can play here, so the first song reports an error; the queue is there.
        let r = e.start_moment_from_words(text).await;
        println!("\n== {text}: {r:?} in {:?}", start.elapsed());
        if let Some(m) = e.moment() {
            if let MomentKind::Words(w) = &m.kind {
                println!("   understood {:?}, loose {}", w.understood(), m.loose);
            }
            show(10);
        }
    }

    let picks =
        std::env::var("PICKS").unwrap_or_else(|_| "Illuminati Aavesham|Jimikki Kammal".into());
    let mut ids = Vec::new();
    for p in picks.split('|') {
        let q = SearchQuery {
            text: p.into(),
            kind: SearchKind::Tracks,
            continuation: None,
        };
        let found = e.search(&q, None).await.remove(0).result.unwrap();
        if let Some(SearchItem::Track(t)) = found.items.into_iter().next() {
            println!("\npick: {} · {}", t.title, t.artist_line());
            ids.push(t.id);
        }
    }
    e.start_moment_from_songs(&ids).await.unwrap();
    e.edit_queue(|_| Ok(())).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    show(12);
}
