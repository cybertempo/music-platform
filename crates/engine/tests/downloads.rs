//! Saved songs live in the app's own folder, with what the listener chose inside.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use lofty::file::TaggedFileExt;
use lofty::tag::{Accessor, ItemKey, Tag};
use music_core::*;
use music_engine::downloads::missing;
use music_engine::*;
use music_library::{DownloadState, DownloadUpdate, PinReason};

fn sample(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../songfile/tests/data");
    std::fs::read(dir.join(name)).unwrap()
}

fn jpeg() -> Vec<u8> {
    let mut d = vec![0xff, 0xd8, 0xff, 0xe0];
    d.extend(vec![1u8; 20_000]);
    d
}

async fn audio(headers: HeaderMap, slow: Arc<AtomicBool>, asked: Arc<AtomicUsize>) -> Response {
    asked.fetch_add(1, SeqCst);
    if slow.load(SeqCst) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let data = sample("tone.webm");
    let range = headers[header::RANGE].to_str().unwrap();
    let (a, b) = range["bytes=".len()..].split_once('-').unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let len = data.len();
    (
        StatusCode::PARTIAL_CONTENT,
        [(header::CONTENT_RANGE, format!("bytes {a}-{b}/{len}"))],
        data[a..=b].to_vec(),
    )
        .into_response()
}

struct Resolver {
    url: String,
}

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "test"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, _: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        assert_eq!(*pref, AudioPreference::default(), "always the best audio");
        Ok(ResolvedStream {
            url: self.url.clone(),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: Some(sample("tone.webm").len() as u64),
            expires_at_unix_ms: None,
            fetch: FetchStrategy::RangeHeader { chunk_bytes: 4096 },
            loudness_db: None,
            resolved_by: "test".into(),
        })
    }
}

/// Knows every song's lyrics and credits, unless it is down.
#[derive(Default)]
struct Info {
    down: AtomicBool,
}

#[async_trait]
impl SongInfo for Info {
    async fn lyrics(&self, _: &Engine, t: &Track) -> Result<Option<String>> {
        if self.down.load(SeqCst) {
            return Err(Error::Offline);
        }
        Ok(Some(format!("[00:01.00] words of {}", t.title)))
    }
    async fn credits(&self, _: &Engine, _: &Track) -> Result<Option<CreditTags>> {
        Ok(Some(CreditTags {
            composers: vec!["Composer".into()],
            ..CreditTags::default()
        }))
    }
}

struct App {
    dir: tempfile::TempDir,
    origin: String,
    info: Arc<Info>,
    /// Makes the audio come slowly.
    slow: Arc<AtomicBool>,
    /// How often audio was asked for.
    asked: Arc<AtomicUsize>,
    engine: Engine,
    _cmds: PlayerCommands,
}

impl App {
    async fn new() -> Self {
        let (slow, asked) = (Arc::<AtomicBool>::default(), Arc::<AtomicUsize>::default());
        let (s, a) = (slow.clone(), asked.clone());
        let app = Router::new()
            .route(
                "/audio",
                get(move |h: HeaderMap| audio(h, s.clone(), a.clone())),
            )
            .route("/cover", get(|| async { jpeg() }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let (engine, _cmds) = open(dir.path(), &origin);
        Self {
            dir,
            origin,
            info: Arc::default(),
            slow,
            asked,
            engine,
            _cmds,
        }
    }
    async fn started() -> Self {
        let app = Self::new().await;
        app.engine.start_downloads(app.info.clone());
        app
    }
    fn reopen(&mut self) {
        (self.engine, self._cmds) = open(self.dir.path(), &self.origin);
        self.engine.start_downloads(self.info.clone());
    }
    fn music(&self) -> PathBuf {
        self.dir.path().join("Music/Xendale")
    }
    fn track(&self, id: &str, title: &str) -> Track {
        let t = Track {
            id: format!("fake:{id}").parse().unwrap(),
            title: title.into(),
            artists: vec![ArtistRef {
                id: None,
                name: "Singer".into(),
            }],
            album: None,
            duration_ms: None,
            track_number: None,
            disc_number: None,
            year: Some(2020),
            isrc: None,
            artwork: vec![Artwork {
                url: format!("{}/cover", self.origin),
                width: None,
                height: None,
            }],
            bpm: None,
            loudness_db: None,
            explicit: false,
        };
        self.engine.remember(std::slice::from_ref(&t));
        t
    }
    async fn save(&self, t: &Track) -> PathBuf {
        let p = self.engine.save(&t.id).await.unwrap();
        self.settle(&t.id).await;
        p
    }
    /// Waits until nothing about the song is on its way.
    async fn settle(&self, id: &TrackId) {
        until(|| {
            let e = self.engine.saved_extras(id);
            !e.is_empty()
                && !e.iter().any(|(_, s)| {
                    matches!(s, ExtraState::Missing { reason } if reason == missing::WAITING)
                })
        })
        .await;
    }
    fn state(&self, id: &TrackId, kind: ExtraKind) -> ExtraState {
        let all = self.engine.saved_extras(id);
        all.into_iter().find(|(k, _)| *k == kind).unwrap().1
    }
}

fn open(dir: &Path, origin: &str) -> (Engine, PlayerCommands) {
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("Music/Xendale"),
        library_dirs: vec![],
    };
    let resolver = Resolver {
        url: format!("{origin}/audio"),
    };
    let reg = Registry::new().with_resolver(Arc::new(resolver)).unwrap();
    Engine::new(env, reg)
}

async fn until(mut done: impl FnMut() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out");
}

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn tag(path: &Path) -> Tag {
    let f = lofty::read_from_path(path).unwrap();
    f.primary_tag().unwrap().clone()
}

fn digest(path: &Path) -> [u8; 32] {
    music_songfile::audio_digest(path).unwrap()
}

fn original() -> [u8; 32] {
    digest(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../songfile/tests/data/tone.webm"))
}

const READY: fn(&ExtraState) -> bool = |s| matches!(s, ExtraState::Ready { .. });

#[tokio::test]
async fn a_saved_song_is_a_tagged_file_in_the_apps_folder() {
    let app = App::started().await;
    let t = app.track("a", "Aaj Ki Raat");
    let path = app.save(&t).await;
    assert_eq!(path, app.music().join("Singer - Aaj Ki Raat.opus"));
    assert_eq!(files(&app.music()), ["Singer - Aaj Ki Raat.opus"]);
    assert_eq!(digest(&path), original(), "the very same audio");

    // By default: info, cover and lyrics; credits only when asked for.
    let tags = tag(&path);
    assert_eq!(tags.title().unwrap(), "Aaj Ki Raat");
    assert_eq!(tags.artist().unwrap(), "Singer");
    assert_eq!(tags.pictures()[0].data(), jpeg());
    assert_eq!(
        tags.get_string(ItemKey::Lyrics),
        Some("[00:01.00] words of Aaj Ki Raat")
    );
    assert_eq!(tags.get_string(ItemKey::Composer), None);
    assert_eq!(app.state(&t.id, ExtraKind::Credits), ExtraState::Off);
    assert!(READY(&app.state(&t.id, ExtraKind::Lyrics)));
    let cover = app.engine.saved_cover(&t.id).unwrap();
    assert_eq!(std::fs::read(cover).unwrap(), jpeg());
    assert_eq!(files(&app.dir.path().join("data/saving")), [""; 0]);
    assert_eq!(app.engine.downloads_status().folder, "Music/Xendale");
    assert_eq!(app.engine.saved_tracks(), [t.id]);
}

#[tokio::test]
async fn just_the_song_when_everything_is_off() {
    let app = App::started().await;
    for (k, _) in app.engine.downloads_status().extras {
        app.engine
            .set_download_extra(k, false, false)
            .await
            .unwrap();
    }
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let f = lofty::read_from_path(&path).unwrap();
    assert!(f.primary_tag().is_none_or(|t| t.items().count() == 0));
    assert!(app.engine.saved_cover(&t.id).is_none());
    assert_eq!(digest(&path), original());
}

#[tokio::test]
async fn choices_apply_to_saved_songs_only_when_asked() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let e = &app.engine;

    e.set_download_extra(ExtraKind::Credits, true, false)
        .await
        .unwrap();
    assert_eq!(app.state(&t.id, ExtraKind::Credits), ExtraState::Off);
    e.set_download_extra(ExtraKind::Credits, true, true)
        .await
        .unwrap();
    app.settle(&t.id).await;
    assert_eq!(tag(&path).get_string(ItemKey::Composer), Some("Composer"));

    e.set_download_extra(ExtraKind::Artwork, false, true)
        .await
        .unwrap();
    until(|| tag(&path).pictures().is_empty()).await;
    until(|| e.saved_cover(&t.id).is_none()).await;
    let tags = tag(&path);
    assert!(tags.get_string(ItemKey::Lyrics).is_some(), "the rest stays");
    assert_eq!(tags.get_string(ItemKey::Composer), Some("Composer"));
    assert_eq!(digest(&path), original());
    assert_eq!(e.saved_tracks(), [t.id], "the rewritten file still counts");
}

#[tokio::test]
async fn lyrics_that_failed_come_at_the_next_start() {
    let mut app = App::started().await;
    app.info.down.store(true, SeqCst);
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let missing = ExtraState::Missing {
        reason: missing::TRY_LATER.into(),
    };
    assert_eq!(app.state(&t.id, ExtraKind::Lyrics), missing);
    assert_eq!(tag(&path).pictures().len(), 1, "the rest is there");

    app.info.down.store(false, SeqCst);
    app.reopen();
    until(|| READY(&app.state(&t.id, ExtraKind::Lyrics))).await;
    assert!(tag(&path).get_string(ItemKey::Lyrics).is_some());
}

#[tokio::test]
async fn songs_saved_by_0_1_0_move_into_the_folder_complete() {
    let app = App::new().await;
    let old_dir = app.dir.path().join("data/offline");
    std::fs::create_dir_all(&old_dir).unwrap();
    let mut songs = Vec::new();
    for n in ["a", "b"] {
        let t = app.track(n, n);
        let old = old_dir.join(format!("fake_{n}.webm"));
        std::fs::write(&old, sample("tone.webm")).unwrap();
        let lib = app.engine.library();
        lib.pin(&t, &PinReason::Manual).unwrap();
        let update = DownloadUpdate {
            state: DownloadState::Ready,
            path: Some(old.to_string_lossy().into_owned()),
            bytes: sample("tone.webm").len() as u64,
            format: Some("opus".into()),
            failure: None,
            verified: true,
        };
        lib.update_download(&t.id, &update).unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
        songs.push(t);
    }
    let order = app.engine.saved_tracks();
    app.engine.start_downloads(app.info.clone());
    for t in &songs {
        app.settle(&t.id).await;
    }
    until(|| files(&old_dir).is_empty()).await;
    assert_eq!(files(&app.music()), ["Singer - a.opus", "Singer - b.opus"]);
    assert_eq!(app.engine.saved_tracks(), order, "same songs, same order");
    let a = app.music().join("Singer - a.opus");
    assert_eq!(digest(&a), original());
    assert!(tag(&a).get_string(ItemKey::Lyrics).is_some());
}

#[tokio::test]
async fn an_unwritable_folder_keeps_the_song_privately() {
    let app = App::started().await;
    // A file where the folder should be: nothing can be created in it.
    std::fs::write(app.dir.path().join("Music"), b"").unwrap();
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    assert!(path.starts_with(app.dir.path().join("data/offline")));
    assert!(!app.engine.downloads_status().folder_works);
    assert_eq!(app.engine.saved_tracks(), std::slice::from_ref(&t.id));
    // The next start doesn't lose or double it.
    let mut app = app;
    app.reopen();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(files(&app.dir.path().join("data/offline")).len(), 1);
    assert_eq!(app.engine.saved_tracks(), [t.id]);
}

#[tokio::test]
async fn changing_the_folder_moves_the_songs() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.save(&t).await;
    // A folder with other things in it: songs get their own folder inside.
    let picked = app.dir.path().join("Podcasts");
    std::fs::create_dir_all(&picked).unwrap();
    std::fs::write(picked.join("talk.mp3"), b"x").unwrap();
    app.engine
        .set_download_folder(Some(picked.clone()))
        .await
        .unwrap();
    until(|| files(&app.music()).is_empty()).await;
    assert_eq!(files(&picked), ["Xendale", "talk.mp3"]);
    let moved = picked.join("Xendale/Singer - Song.opus");
    assert!(tag(&moved).get_string(ItemKey::Lyrics).is_some());
    assert_eq!(app.engine.saved_tracks(), std::slice::from_ref(&t.id));

    // Refused: nothing changes.
    let bad = app
        .engine
        .set_download_folder(Some(picked.join("talk.mp3")))
        .await;
    assert!(matches!(bad, Err(Error::Invalid { .. })), "{bad:?}");
    assert!(moved.exists());
    app.engine.set_download_folder(None).await.unwrap();
    until(|| !moved.exists()).await;
    assert_eq!(files(&app.music()), ["Singer - Song.opus"]);
    assert_eq!(app.engine.saved_tracks(), [t.id]);
}

#[tokio::test]
async fn removing_a_download_deletes_only_its_own_file() {
    let app = App::started().await;
    let (a, b) = (app.track("a", "Same"), app.track("b", "Same"));
    app.save(&a).await;
    app.save(&b).await;
    assert_eq!(
        files(&app.music()),
        ["Singer - Same (2).opus", "Singer - Same.opus"]
    );
    std::fs::write(app.music().join("mine.mp3"), b"x").unwrap();
    app.engine.unsave(&a.id).await.unwrap();
    assert_eq!(files(&app.music()), ["Singer - Same (2).opus", "mine.mp3"]);
    assert_eq!(app.engine.saved_tracks(), [b.id]);
    assert!(app.engine.saved_cover(&a.id).is_none());
    assert!(app.engine.saved_extras(&a.id).is_empty());
    // It can be saved again.
    app.save(&a).await;
    assert!(app.music().join("Singer - Same.opus").exists());
}

#[tokio::test]
async fn saving_twice_at_once_keeps_one_file() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let (x, y) = tokio::join!(app.engine.save(&t.id), app.engine.save(&t.id));
    assert_eq!(x.unwrap(), y.unwrap());
    app.settle(&t.id).await;
    assert_eq!(files(&app.music()).len(), 1);
}

#[tokio::test]
async fn a_song_deleted_in_a_file_manager_is_no_longer_listed() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    std::fs::remove_file(&path).unwrap();
    assert!(app.engine.saved_tracks().is_empty());
    assert_eq!(app.save(&t).await, path);
}

#[tokio::test]
async fn saves_wait_for_wifi_when_the_listener_asked() {
    let app = App::started().await;
    let (a, b) = (app.track("a", "A"), app.track("b", "B"));
    app.save(&a).await;
    app.engine.set_wifi_only_saves(true).unwrap();
    app.engine.set_on_mobile_data(true);
    assert!(matches!(
        app.engine.save(&b.id).await,
        Err(Error::NeedsWifi)
    ));
    assert!(app.engine.save(&a.id).await.is_ok(), "already here");
    app.engine.set_on_mobile_data(false);
    app.save(&b).await;
}

#[tokio::test]
async fn a_song_retagged_by_another_app_is_still_saved() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let mut tags = tag(&path);
    tags.insert_text(ItemKey::Comment, "x".repeat(5000));
    lofty::tag::TagExt::save_to_path(&tags, &path, lofty::config::WriteOptions::default()).unwrap();
    assert!(app.engine.saved_tracks().contains(&t.id));
    assert_eq!(app.save(&t).await, path);
    assert_eq!(files(&app.music()).len(), 1, "no second copy");

    // A cut-off file is not the song, and saving again gets a whole one.
    let whole = std::fs::read(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    assert!(app.engine.saved_tracks().is_empty());
    assert_eq!(digest(&app.save(&t).await), original());
}

#[tokio::test]
async fn an_extra_turned_off_while_offline_goes_and_the_rest_stays() {
    let mut app = App::started().await;
    app.engine
        .set_download_extra(ExtraKind::Credits, true, false)
        .await
        .unwrap();
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    app.info.down.store(true, SeqCst);
    app.engine
        .set_download_extra(ExtraKind::Artwork, false, true)
        .await
        .unwrap();
    until(|| tag(&path).pictures().is_empty()).await;
    let rest = |tags: Tag| {
        assert!(tags.get_string(ItemKey::Lyrics).is_some());
        assert_eq!(tags.get_string(ItemKey::Composer), Some("Composer"));
    };
    rest(tag(&path));
    assert!(READY(&app.state(&t.id, ExtraKind::Lyrics)));

    // The app closes before the file is written: the next start finishes the job.
    app.engine
        .set_download_extra(ExtraKind::Credits, false, false)
        .await
        .unwrap();
    let lib = app.engine.library();
    lib.set_extra(&t.id, ExtraKind::Credits, &ExtraState::Off)
        .unwrap();
    lib.set_setting("downloads.rewrites", &[&t.id]).unwrap();
    app.reopen();
    until(|| tag(&path).get_string(ItemKey::Composer).is_none()).await;
    assert!(tag(&path).get_string(ItemKey::Lyrics).is_some());
    assert_eq!(digest(&path), original());
}

#[tokio::test]
async fn a_running_save_stops_when_wifi_drops_and_goes_on_later() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.engine.set_wifi_only_saves(true).unwrap();
    app.slow.store(true, SeqCst);
    let (engine, id) = (app.engine.clone(), t.id.clone());
    let save = tokio::spawn(async move { engine.save(&id).await });
    until(|| app.asked.load(SeqCst) >= 2).await;
    app.engine.set_on_mobile_data(true);
    assert_eq!(save.await.unwrap(), Err(Error::NeedsWifi));
    let asked = app.asked.load(SeqCst);
    app.engine.set_on_mobile_data(false);
    app.slow.store(false, SeqCst);
    let path = app.save(&t).await;
    assert_eq!(digest(&path), original());
    let chunks = sample("tone.webm").len().div_ceil(4096);
    assert!(asked < chunks, "stopped early: {asked} of {chunks}");
}
