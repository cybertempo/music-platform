//! The setup and home rows against the real YouTube Music. Run by hand:
//! `cargo test -p music-engine --test taste_live -- --ignored --nocapture`
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::time::Instant;

use music_core::*;
use music_engine::{Engine, Library, Registry};
use source_ytmusic::YtMusicSource;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the network"]
async fn setup_and_home() {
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

    for l in music_recommend::LANGUAGES {
        e.set_taste_languages(vec![l.code.into()]).unwrap();
        let start = Instant::now();
        let r = e.suggested_artists().await;
        let names = r.map(|a| {
            (
                a.len(),
                a.into_iter().take(8).map(|a| a.name).collect::<Vec<_>>(),
            )
        });
        eprintln!("LANG {} {:?} {names:?}", l.name, start.elapsed());
    }

    e.set_taste_languages(vec!["ml".into(), "ta".into(), "en".into()])
        .unwrap();
    let artists = e.suggested_artists().await.unwrap();
    for a in artists.into_iter().take(4) {
        let photo = e.artist_photo(&a.id).await.unwrap();
        assert!(!photo.artwork.is_empty(), "{} has a photo", photo.name);
        let similar = e.similar_artists(&a.id).await.unwrap();
        println!(
            "{} ~ {:?}",
            a.name,
            similar.iter().map(|a| &a.name).collect::<Vec<_>>()
        );
        e.set_taste_artist(a, true).unwrap();
    }
    for pass in ["first", "stored"] {
        let start = Instant::now();
        let home = e.home().await;
        println!(
            "\n== home, {pass}: {:?}, {:?}",
            start.elapsed(),
            home.failures
        );
        for s in &home.shelves {
            println!("-- {} ({} items)", s.title, s.items.len());
            for i in s.items.iter().take(if s.id == "me:mix" { 25 } else { 4 }) {
                match i {
                    SearchItem::Track(t) => println!("   {} · {}", t.title, t.artist_line()),
                    SearchItem::Album(a) => println!("   {} ({:?})", a.title, a.year),
                    SearchItem::Artist(a) => println!("   {}", a.name),
                    SearchItem::Playlist(p) => println!("   {}", p.title),
                }
            }
        }
        assert_eq!(home.shelves[0].id, "me:mix");
    }
}
