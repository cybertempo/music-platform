//! First-launch setup and the home rows made from it.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, Library, PlayerCommands, Registry};
use music_library::BlockTarget;
use music_recommend::SetupStatus;

/// Artist `x` has ten songs, one new album, one old one, and `x-like` as a similar artist.
/// "Malayalam hits" finds a list by `ml0`..`ml9`; nothing else is found.
#[derive(Default)]
struct Source {
    down: AtomicBool,
    lookups: AtomicUsize,
}

struct Shared(SourceId, Arc<Source>);

impl Shared {
    fn answer(&self) -> Result<()> {
        self.1.lookups.fetch_add(1, SeqCst);
        if self.1.down.load(SeqCst) {
            Err(Error::Offline)
        } else {
            Ok(())
        }
    }
}

fn aid(n: &str) -> ArtistId {
    format!("s:{n}").parse().unwrap()
}

fn artist(n: &str) -> Artist {
    Artist {
        id: aid(n),
        name: n.into(),
        artwork: vec![Artwork {
            url: format!("https://photo.invalid/{n}"),
            width: None,
            height: None,
        }],
    }
}

fn song(n: &str, by: &str) -> Track {
    Track {
        id: format!("s:{n}").parse().unwrap(),
        title: n.into(),
        artists: vec![ArtistRef {
            id: Some(aid(by)),
            name: by.into(),
        }],
        album: None,
        duration_ms: None,
        track_number: None,
        disc_number: None,
        year: None,
        isrc: None,
        artwork: vec![Artwork {
            url: format!("https://cover.invalid/{n}"),
            width: None,
            height: None,
        }],
        bpm: None,
        loudness_db: None,
        explicit: false,
    }
}

fn album(by: &str, year: u16) -> Album {
    Album {
        id: format!("s:{by}-{year}").parse().unwrap(),
        title: format!("{by} {year}"),
        artists: vec![],
        year: Some(year),
        track_count: None,
        artwork: vec![],
    }
}

#[async_trait]
impl MusicSource for Shared {
    fn id(&self) -> &SourceId {
        &self.0
    }
    fn display_name(&self) -> &str {
        "S"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: true,
            artists: true,
            playlists: true,
            ..Default::default()
        }
    }
    async fn track(&self, _: &TrackId) -> Result<Track> {
        Err(Error::not_found("track"))
    }
    async fn home(&self) -> Result<Vec<Shelf>> {
        self.answer()?;
        Ok(vec![Shelf {
            id: "s:charts".into(),
            title: "Top artists".into(),
            items: vec![SearchItem::Artist(artist("chart"))],
        }])
    }
    async fn search(&self, q: &SearchQuery) -> Result<Page<SearchItem>> {
        self.answer()?;
        assert_eq!(q.kind, SearchKind::Playlists);
        let list = |id: &str, title: &str| {
            SearchItem::Playlist(Playlist {
                id: format!("s:{id}").parse().unwrap(),
                title: title.into(),
                owner: None,
                description: None,
                track_count: None,
                artwork: vec![],
                revision: None,
            })
        };
        Ok(Page::last(if q.text == "Malayalam hits" {
            vec![list("wrong", "Tamil Party"), list("ml", "Malayalam Hot 50")]
        } else {
            vec![]
        }))
    }
    async fn playlist_tracks(
        &self,
        id: &PlaylistId,
        _: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        self.answer()?;
        assert_eq!(id.local(), "ml", "only the list named after the language");
        Ok(Page::last(
            (0..40)
                .map(|i| song(&format!("ml-song{i}"), &format!("ml{}", i % 10)))
                .collect(),
        ))
    }
    async fn artist(&self, id: &ArtistId) -> Result<ArtistDetails> {
        self.answer()?;
        let n = id.local();
        Ok(ArtistDetails {
            artist: artist(n),
            top_tracks: (0..10).map(|i| song(&format!("{n}-{i}"), n)).collect(),
            albums: Page::last(vec![album(n, 1999), album(n, 2999)]),
            similar: vec![artist(&format!("{n}-like"))],
        })
    }
}

struct Setup {
    e: Engine,
    source: Arc<Source>,
    _cmds: PlayerCommands,
    _dir: tempfile::TempDir,
}

fn setup(off: Option<Feature>) -> Setup {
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
    let source = Arc::new(Source::default());
    let mut features = Features::default();
    if let Some(f) = off {
        features = features.without(f);
    }
    let reg = Registry::new()
        .with_features(features)
        .with_source(Arc::new(Shared(
            SourceId::new("s").unwrap(),
            source.clone(),
        )))
        .unwrap();
    let (e, cmds) = Engine::with_library(env, reg, Library::open_in_memory("d").unwrap());
    Setup {
        e,
        source,
        _cmds: cmds,
        _dir: dir,
    }
}

async fn rows(e: &Engine) -> Vec<String> {
    e.home().await.shelves.into_iter().map(|s| s.id).collect()
}

async fn mix(e: &Engine) -> Vec<Track> {
    let home = e.home().await;
    let shelf = home.shelves.into_iter().find(|s| s.id == "me:mix").unwrap();
    shelf
        .items
        .into_iter()
        .map(|i| match i {
            SearchItem::Track(t) => t,
            _ => panic!("only songs"),
        })
        .collect()
}

#[tokio::test]
async fn setup_offers_artists_in_the_chosen_languages() {
    let s = setup(None);
    assert_eq!(s.e.taste().status, SetupStatus::Needed);
    let names = |a: Vec<Artist>| a.into_iter().map(|a| a.name).collect::<Vec<_>>();

    assert_eq!(
        names(s.e.suggested_artists().await.unwrap()),
        ["chart", "chart-like"],
        "a short list is filled with similar artists"
    );
    assert!(s.e.set_taste_languages(vec!["xx".into()]).is_err());
    s.e.set_taste_languages(vec!["ml".into(), "ml".into()])
        .unwrap();
    assert_eq!(s.e.taste().languages, ["ml"]);
    let found = s.e.suggested_artists().await.unwrap();
    assert_eq!(found.len(), 10);
    assert_eq!(found[0].name, "ml0");
    assert_eq!(
        names(s.e.similar_artists(&aid("ml0")).await.unwrap()),
        ["ml0-like"]
    );
    s.e.library()
        .block(BlockTarget::Artist(aid("ml0")))
        .unwrap();
    assert_eq!(s.e.suggested_artists().await.unwrap()[0].name, "ml1");
}

#[tokio::test]
async fn picks_are_kept_and_get_their_photo() {
    let s = setup(None);
    let cover = Artist {
        artwork: song("x", "a").artwork,
        ..artist("a")
    };
    s.e.set_taste_artist(cover.clone(), true).unwrap();
    s.e.set_taste_artist(cover, true).unwrap();
    s.e.set_taste_artist(artist("b"), true).unwrap();
    s.e.set_taste_artist(artist("b"), false).unwrap();
    s.e.artist_photo(&aid("a")).await.unwrap();
    assert_eq!(s.e.taste().artists, [artist("a")]);

    s.e.end_taste_setup(true).unwrap();
    assert_eq!(s.e.taste().status, SetupStatus::Skipped);
    s.e.end_taste_setup(false).unwrap();
    s.e.end_taste_setup(true).unwrap();
    assert_eq!(s.e.taste().status, SetupStatus::Done, "closing an edit");
}

#[tokio::test]
async fn home_follows_the_picks() {
    let s = setup(None);
    assert_eq!(rows(&s.e).await, ["s:charts"], "nothing known yet");
    for i in 0..8 {
        s.e.set_taste_artist(artist(&format!("a{i}")), true)
            .unwrap();
    }
    s.e.set_taste_languages(vec!["ml".into()]).unwrap();
    assert_eq!(
        rows(&s.e).await,
        [
            "me:mix",
            "me:new-from-artists",
            "me:similar-artists",
            "me:language-ml",
            "s:charts"
        ]
    );
    let home = s.e.home().await;
    assert_eq!(home.shelves[3].title, "Popular in Malayalam");
    assert_eq!(home.shelves[1].items.len(), 8, "no 1999 albums");

    let m = mix(&s.e).await;
    let familiar = |m: &[Track]| {
        m.iter()
            .filter(|t| t.artists[0].name.len() == 2 && t.artists[0].name.starts_with('a'))
            .count()
    };
    assert_eq!((m.len(), familiar(&m)), (25, 17), "69% of 25");
    assert!(
        s.e.library().track(&m[0].id).unwrap().is_some(),
        "can be played by ID"
    );
    s.e.set_familiar_percent(20).unwrap();
    assert_eq!(familiar(&mix(&s.e).await), 5);
    assert!(s.e.set_familiar_percent(101).is_err());

    let gone = m[0].artists[0].id.clone().unwrap();
    s.e.library()
        .block(BlockTarget::Artist(gone.clone()))
        .unwrap();
    assert!(
        mix(&s.e)
            .await
            .iter()
            .all(|t| t.artists[0].id.as_ref() != Some(&gone)),
        "a blocked artist never comes back"
    );
}

#[tokio::test]
async fn a_liked_song_is_enough_without_the_setup() {
    let s = setup(None);
    s.e.library().like(&song("fav", "a")).unwrap();
    let r = rows(&s.e).await;
    assert_eq!(r[..2], ["me:mix", "me:liked"]);
}

#[tokio::test]
async fn picks_load_once_and_work_offline() {
    let s = setup(None);
    s.e.set_taste_artist(artist("a"), true).unwrap();
    let online = mix(&s.e).await;
    let after_first = s.source.lookups.load(SeqCst);
    s.source.down.store(true, SeqCst);
    assert_eq!(mix(&s.e).await, online);
    assert_eq!(
        s.source.lookups.load(SeqCst),
        after_first + 1,
        "only the charts are asked again"
    );
    assert_eq!(s.e.home().await.failures.len(), 1);

    s.e.set_taste_languages(vec!["ml".into()]).unwrap();
    assert!(matches!(s.e.suggested_artists().await, Err(Error::Offline)));
}

#[tokio::test]
async fn each_part_can_be_left_out() {
    let s = setup(Some(Feature::Recommendations));
    s.e.set_taste_artist(artist("a"), true).unwrap();
    assert_eq!(rows(&s.e).await, ["s:charts"]);
    assert!(s.e.set_familiar_percent(50).is_err());

    let s = setup(Some(Feature::TasteSetup));
    assert!(s.e.set_taste_artist(artist("a"), true).is_err());
    assert!(s.e.suggested_artists().await.is_err());
    s.e.library().like(&song("fav", "a")).unwrap();
    assert_eq!(rows(&s.e).await[0], "me:mix", "still learns from likes");
}

#[tokio::test]
async fn dislikes_from_before_are_ignored_once_the_feature_is_off() {
    for (off, plays_a) in [(None, false), (Some(Feature::Dislikes), true)] {
        let s = setup(off);
        s.e.library().like(&song("liked", "fav")).unwrap();
        s.e.library().like(&song("liked too", "a")).unwrap();
        s.e.library().dislike(&song("no", "a")).unwrap();
        let more_by_a = |t: &Track| t.title.starts_with("a-");
        assert_eq!(mix(&s.e).await.iter().any(more_by_a), plays_a, "{off:?}");
    }
}
