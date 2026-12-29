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
use music_engine::downloads::{FileStep, missing};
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

/// Knows every song's lyrics and credits, unless it is down or doesn't answer.
#[derive(Default)]
struct Info {
    down: AtomicBool,
    silent: AtomicBool,
}

#[async_trait]
impl SongInfo for Info {
    async fn lyrics(&self, _: &Engine, t: &Track) -> Result<Option<String>> {
        if self.down.load(SeqCst) {
            return Err(Error::Offline);
        }
        while self.silent.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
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
    fn reopen_strict(&mut self, strict: bool) {
        (self.engine, self._cmds) = open(self.dir.path(), &self.origin);
        if !strict {
            self.engine.without_strict_renames();
        }
        self.engine.start_downloads(self.info.clone());
    }
    fn reopen(&mut self) {
        (self.engine, self._cmds) = open(self.dir.path(), &self.origin);
        self.engine.start_downloads(self.info.clone());
    }
    fn reopen_without_downloads(&mut self) {
        let features = Features::default().without(Feature::Downloads);
        (self.engine, self._cmds) = open_with(self.dir.path(), &self.origin, features);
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
        until(|| self.has_its_extras(id)).await;
    }
    /// Waits until every turned-off extra is out of the files.
    async fn rewritten(&self) {
        until(|| self.nothing_to_rewrite()).await;
    }
    /// Whether the job that adds extras to a saved song is over.
    fn has_its_extras(&self, id: &TrackId) -> bool {
        let extras = self.engine.saved_extras(id);
        let waits = |s: &ExtraState| matches!(s, ExtraState::Missing { reason } if reason == missing::WAITING);
        !extras.is_empty() && !extras.iter().any(|(_, s)| waits(s))
    }
    fn nothing_to_rewrite(&self) -> bool {
        let library = self.engine.library();
        let left = library.setting::<Vec<TrackId>>("downloads.rewrites");
        left.unwrap().is_none_or(|l| l.is_empty())
    }
    /// Another connection to the library, to make some writes fail.
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.dir.path().join("data/library.db")).unwrap()
    }
    fn break_writes(&self, when: &str) {
        let sql =
            format!("CREATE TRIGGER broken BEFORE {when} BEGIN SELECT RAISE(ABORT, 'x'); END");
        self.db().execute_batch(&sql).unwrap();
    }
    fn mend_writes(&self) {
        self.db().execute_batch("DROP TRIGGER broken").unwrap();
    }
    fn state(&self, id: &TrackId, kind: ExtraKind) -> ExtraState {
        let all = self.engine.saved_extras(id);
        all.into_iter().find(|(k, _)| *k == kind).unwrap().1
    }
}

fn open(dir: &Path, origin: &str) -> (Engine, PlayerCommands) {
    open_with(dir, origin, Features::default())
}

fn open_with(dir: &Path, origin: &str, features: Features) -> (Engine, PlayerCommands) {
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
    let reg = Registry::new()
        .with_features(features)
        .with_resolver(Arc::new(resolver))
        .unwrap();
    Engine::new(env, reg)
}

async fn until(mut done: impl FnMut() -> bool) {
    // Long, because other tests and slow disks share the machine.
    for _ in 0..2000 {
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
    app.rewritten().await;
    assert!(tag(&path).pictures().is_empty());
    until(|| e.saved_cover(&t.id).is_none()).await;
    let tags = tag(&path);
    assert!(tags.get_string(ItemKey::Lyrics).is_some(), "the rest stays");
    assert_eq!(tags.get_string(ItemKey::Composer), Some("Composer"));
    assert_eq!(digest(&path), original());
    assert_eq!(e.saved_tracks(), [t.id], "the rewritten file still counts");
}

/// Fails the test at any change to a file others can reach, from now on.
fn no_changes(app: &App) {
    app.engine.watch_download_files(|step, path| {
        // Not a panic: that would only stop the background job.
        eprintln!("{step:?} {path:?} (nobody asked for this)");
        std::process::abort();
    });
}

#[tokio::test]
async fn a_song_is_put_into_the_folder_once_and_complete() {
    for strict in [true, false] {
        let app = App::started().await;
        if !strict {
            app.engine.without_strict_renames();
        }
        let steps = Arc::new(std::sync::Mutex::new(Vec::new()));
        let s = steps.clone();
        app.engine
            .watch_download_files(move |step, _| s.lock().unwrap().push(step));
        let t = app.track("a", "Song");
        let path = app.engine.save(&t.id).await.unwrap();
        assert!(tag(&path).get_string(ItemKey::Lyrics).is_some());
        assert_eq!(tag(&path).pictures().len(), 1);
        app.settle(&t.id).await;
        let b = app.save(&app.track("b", "Other")).await;
        assert!(b.exists());
        use FileStep::{Create, Delete, Name, Write};
        let steps = steps.lock().unwrap().clone();
        if strict {
            assert_eq!(steps, [Create, Write, Name, Create, Write, Name]);
        } else {
            // The first song finds out that the folder can't do it.
            let first = [Create, Write, Name, Delete, Create, Write];
            assert_eq!(steps, [&first[..], &[Create, Write]].concat());
        }
    }
}

#[tokio::test]
async fn lyrics_that_failed_come_later_for_the_app_only() {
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
    (app.engine, app._cmds) = open(app.dir.path(), &app.origin);
    no_changes(&app);
    let before = std::fs::read(&path).unwrap();
    app.engine.start_downloads(app.info.clone());
    until(|| READY(&app.state(&t.id, ExtraKind::Lyrics))).await;
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the file stays as it is"
    );

    // They go in when the listener asks for lyrics in the saved songs.
    app.engine.watch_download_files(|_, _| {});
    let e = &app.engine;
    e.set_download_extra(ExtraKind::Lyrics, true, true)
        .await
        .unwrap();
    app.rewritten().await;
    assert!(tag(&path).get_string(ItemKey::Lyrics).is_some());
    // Asking again changes nothing.
    no_changes(&app);
    e.set_download_extra(ExtraKind::Lyrics, true, true)
        .await
        .unwrap();
    app.rewritten().await;
}

#[tokio::test]
async fn a_song_doesnt_wait_long_for_slow_lyrics() {
    let app = App::started().await;
    app.info.silent.store(true, SeqCst);
    let t = app.track("a", "Song");
    let start = std::time::Instant::now();
    let path = app.engine.save(&t.id).await.unwrap();
    let took = start.elapsed().as_secs();
    assert!((10..20).contains(&took), "{took} s");
    assert_eq!(tag(&path).pictures().len(), 1);
    assert!(!READY(&app.state(&t.id, ExtraKind::Lyrics)));
    no_changes(&app);
    app.info.silent.store(false, SeqCst);
    app.settle(&t.id).await;
    assert!(READY(&app.state(&t.id, ExtraKind::Lyrics)));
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
    // Not by opening the file: on Windows that gets in the way of replacing it.
    app.rewritten().await;
    assert!(tag(&path).pictures().is_empty());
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
    app.rewritten().await;
    assert_eq!(tag(&path).get_string(ItemKey::Composer), None);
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

// ---- files that aren't the app's -------------------------------------------------

#[tokio::test]
async fn files_with_the_names_temporary_files_once_had_stay() {
    let app = App::started().await;
    std::fs::create_dir_all(app.music()).unwrap();
    let names = [
        "Singer - Song.part.opus",
        "xendale-check-2.opus",
        "xendale-check.opus",
    ];
    for n in names {
        std::fs::write(app.music().join(n), n).unwrap();
    }
    app.engine.set_download_folder(None).await.unwrap();
    let t = app.track("a", "Song");
    app.save(&t).await;
    for n in names {
        assert_eq!(std::fs::read(app.music().join(n)).unwrap(), n.as_bytes());
    }
    assert_eq!(files(&app.music()).len(), 4, "and nothing is left behind");
}

#[tokio::test]
async fn a_file_put_in_a_songs_place_is_never_deleted_moved_or_listed() {
    // Another length, and the same length.
    for same_length in [false, true] {
        let app = App::started().await;
        let t = app.track("a", "Song");
        let path = app.save(&t).await;
        let n = std::fs::metadata(&path).unwrap().len() as usize;
        let mine = vec![7u8; if same_length { n } else { 20 }];
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, &mine).unwrap();
        assert!(app.engine.saved_tracks().is_empty());

        let other = app.dir.path().join("Other/Xendale");
        app.engine
            .set_download_folder(Some(other.clone()))
            .await
            .unwrap();
        app.engine
            .set_download_extra(ExtraKind::Lyrics, false, true)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(std::fs::read(&path).unwrap(), mine);
        assert!(files(&other).is_empty());

        // Saving again makes a new file; removing it leaves the other one.
        app.engine.set_download_folder(None).await.unwrap();
        let again = app.save(&t).await;
        assert_eq!(again, app.music().join("Singer - Song (2).opus"));
        app.engine.unsave(&t.id).await.unwrap();
        assert_eq!(files(&app.music()), ["Singer - Song.opus"]);
        assert_eq!(std::fs::read(&path).unwrap(), mine);
    }
}

#[tokio::test]
async fn removing_a_song_leaves_a_file_that_replaced_it() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    std::fs::write(&path, b"my own recording").unwrap();
    app.engine.unsave(&t.id).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"my own recording");
    assert!(app.engine.saved_extras(&t.id).is_empty(), "the record goes");
}

#[tokio::test]
async fn a_file_waiting_to_be_deleted_is_checked_first() {
    let mut app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let (ours, reused) = (app.music().join("Ours.opus"), app.music().join("Old.opus"));
    std::fs::copy(&path, &ours).unwrap();
    std::fs::write(&reused, b"my own recording").unwrap();
    let left = |p: &Path| serde_json::json!({ "path": p, "audio": original() });
    let all = [left(&ours), left(&reused)];
    let lib = app.engine.library();
    lib.set_setting("downloads.leftovers", &all).unwrap();
    app.reopen();
    until(|| !ours.exists()).await;
    assert!(path.exists());
    assert_eq!(std::fs::read(&reused).unwrap(), b"my own recording");
}

#[tokio::test]
async fn a_song_with_edited_tags_is_still_the_apps_to_move_and_remove() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let edit = |p: &Path| {
        let mut tags = tag(p);
        tags.insert_text(ItemKey::Comment, "x".repeat(5000));
        lofty::tag::TagExt::save_to_path(&tags, p, lofty::config::WriteOptions::default()).unwrap();
    };
    edit(&path);
    let other = app.dir.path().join("Other/Xendale");
    app.engine
        .set_download_folder(Some(other.clone()))
        .await
        .unwrap();
    until(|| !path.exists()).await;
    let moved = other.join("Singer - Song.opus");
    edit(&moved);
    app.engine.unsave(&t.id).await.unwrap();
    assert!(files(&other).is_empty());
}

// ---- interruptions ---------------------------------------------------------------

/// Where writing a save down can stop, after its file is in the folder.
const SAVE_STOPS: [&str; 4] = [
    "INSERT ON pins",
    "INSERT ON downloads",
    "INSERT ON settings WHEN NEW.key LIKE 'downloads.audio.%'",
    "INSERT ON settings WHEN NEW.key = 'downloads.jobs' AND NEW.value = '[]'",
];

#[tokio::test]
async fn a_save_that_couldnt_be_written_down_leaves_one_known_file() {
    for stop in SAVE_STOPS {
        for restart in [false, true] {
            let mut app = App::started().await;
            let t = app.track("a", "Song");
            app.break_writes(stop);
            assert!(app.engine.save(&t.id).await.is_err(), "{stop}");
            assert_eq!(files(&app.music()), ["Singer - Song.opus"], "{stop}");
            app.mend_writes();
            if restart {
                app.reopen();
                until(|| app.engine.saved_tracks() == std::slice::from_ref(&t.id)).await;
            }
            let path = app.save(&t).await;
            assert_eq!(files(&app.music()), ["Singer - Song.opus"], "{stop}");
            assert_eq!(digest(&path), original());
            until(|| tag(&path).get_string(ItemKey::Lyrics).is_some()).await;
            app.engine.unsave(&t.id).await.unwrap();
            assert!(files(&app.music()).is_empty(), "{stop}");
        }
    }
}

#[tokio::test]
async fn a_move_that_couldnt_be_written_down_is_done_at_the_next_start() {
    for stop in [
        "INSERT ON settings WHEN NEW.key = 'downloads.leftovers'",
        "UPDATE ON downloads",
        "INSERT ON settings WHEN NEW.key LIKE 'downloads.audio.%'",
        "INSERT ON settings WHEN NEW.key = 'downloads.jobs' AND NEW.value = '[]'
         AND (SELECT value FROM settings WHERE key = NEW.key) LIKE '%Singer - Song%'",
    ] {
        let mut app = App::started().await;
        let t = app.track("a", "Song");
        let old = app.save(&t).await;
        let other = app.dir.path().join("Other/Xendale");
        app.break_writes(stop);
        app.engine
            .set_download_folder(Some(other.clone()))
            .await
            .unwrap();
        let moved = other.join("Singer - Song.opus");
        until(|| moved.exists()).await;
        until(|| app.engine.downloads_status().moving.is_none()).await;
        assert_eq!(app.engine.saved_tracks(), std::slice::from_ref(&t.id));
        app.mend_writes();
        app.reopen();
        until(|| !old.exists()).await;
        assert_eq!(files(&other), ["Singer - Song.opus"], "{stop}");
        assert_eq!(app.engine.saved_tracks(), [t.id], "{stop}");
        assert_eq!(digest(&moved), original());
    }
}

#[tokio::test]
async fn a_file_that_cant_be_rewritten_now_is_tried_again_without_a_restart() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    app.break_writes("INSERT ON settings WHEN NEW.key = 'downloads.jobs'");
    app.engine
        .set_download_extra(ExtraKind::Artwork, false, true)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(tag(&path).pictures().len(), 1);
    app.mend_writes();
    app.rewritten().await;
    assert!(tag(&path).pictures().is_empty());
}

// ---- switches --------------------------------------------------------------------

#[tokio::test]
async fn extras_wait_for_wifi_and_then_come_by_themselves() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let e = &app.engine;
    e.set_wifi_only_saves(true).unwrap();
    e.set_on_mobile_data(true);
    e.set_download_extra(ExtraKind::Credits, true, true)
        .await
        .unwrap();
    app.settle(&t.id).await;
    let held = ExtraState::Missing {
        reason: missing::NEEDS_WIFI.into(),
    };
    assert_eq!(app.state(&t.id, ExtraKind::Credits), held);
    assert_eq!(tag(&path).get_string(ItemKey::Composer), None);
    // Taking one out needs no network, and the rest stays.
    e.set_download_extra(ExtraKind::Artwork, false, true)
        .await
        .unwrap();
    app.rewritten().await;
    assert!(tag(&path).pictures().is_empty());
    assert!(tag(&path).get_string(ItemKey::Lyrics).is_some());

    e.set_on_mobile_data(false);
    until(|| READY(&app.state(&t.id, ExtraKind::Credits))).await;
    // They came by themselves, so they are for the app; the file stays as it is.
    assert_eq!(tag(&path).get_string(ItemKey::Composer), None);

    // The cover waits too, until the listener lifts the rule.
    e.set_on_mobile_data(true);
    e.set_download_extra(ExtraKind::Artwork, true, true)
        .await
        .unwrap();
    app.settle(&t.id).await;
    assert_eq!(app.state(&t.id, ExtraKind::Artwork), held);
    e.set_wifi_only_saves(false).unwrap();
    until(|| READY(&app.state(&t.id, ExtraKind::Artwork))).await;
    assert!(e.saved_cover(&t.id).is_some());
    assert!(tag(&path).pictures().is_empty());

    // Asked for again, both go into the file.
    e.set_download_extra(ExtraKind::Credits, true, true)
        .await
        .unwrap();
    app.rewritten().await;
    assert_eq!(tag(&path).pictures().len(), 1);
    assert_eq!(tag(&path).get_string(ItemKey::Composer), Some("Composer"));
}

#[tokio::test]
async fn with_downloads_off_nothing_changes_but_songs_play_and_can_go() {
    let mut app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    app.reopen_without_downloads();
    let e = &app.engine;
    let picked = app.dir.path().join("Picked");
    let r = e.set_download_folder(Some(picked.clone())).await;
    assert!(matches!(r, Err(Error::Unsupported { .. })), "{r:?}");
    assert!(!picked.exists());
    let r = e.set_download_extra(ExtraKind::Credits, true, true).await;
    assert!(matches!(r, Err(Error::Unsupported { .. })), "{r:?}");
    assert!(!e.wants_extra(ExtraKind::Credits));
    assert_eq!(e.saved_tracks(), std::slice::from_ref(&t.id));
    e.unsave(&t.id).await.unwrap();
    assert!(!path.exists());
}

// ---- someone else's file at the last moment --------------------------------------

const MINE: &[u8] = b"someone else's file";

/// Puts someone else's file at a path the moment before the app changes it, once.
fn swap_at(app: &App, step: FileStep) -> Arc<std::sync::Mutex<Option<PathBuf>>> {
    let seen = Arc::new(std::sync::Mutex::new(None));
    let s = seen.clone();
    app.engine.watch_download_files(move |now, path| {
        let mut s = s.lock().unwrap();
        if now == step && s.is_none() {
            // Another file, not another content: it may be there before the app's goes.
            let _ = std::fs::rename(path, path.with_extension("was"));
            std::fs::write(path, MINE).unwrap();
            *s = Some(path.to_owned());
        }
    });
    seen
}

fn mine(p: &Path) -> bool {
    std::fs::read(p).is_ok_and(|b| b == MINE)
}

/// How many of someone else's files are in a folder, under any name.
fn mine_in(dir: &Path) -> usize {
    files(dir).iter().filter(|f| mine(&dir.join(f))).count()
}

#[tokio::test]
async fn a_name_taken_while_saving_is_left_alone() {
    use FileStep::{Create, Name, Write};
    for (step, strict) in [
        (Create, true),
        (Write, true),
        (Name, true),
        (Create, false),
        (Write, false),
    ] {
        let app = App::started().await;
        if !strict {
            app.engine.without_strict_renames();
            // The app finds out with the first song.
            app.save(&app.track("x", "X")).await;
        }
        let t = app.track("a", "Song");
        let seen = swap_at(&app, step);
        let path = app.save(&t).await;
        let taken = seen.lock().unwrap().clone().unwrap();
        assert!(mine(&taken), "{step:?}");
        let name = app.music().join("Singer - Song.opus");
        if strict && step != Name {
            assert_ne!(taken, name, "a random name");
            assert_eq!(path, name);
        } else {
            assert_eq!(taken, name);
            assert_eq!(path, app.music().join("Singer - Song (2).opus"));
        }
        assert_eq!(digest(&path), original());
        assert!(app.engine.saved_tracks().contains(&t.id));
    }
}

#[tokio::test]
async fn a_save_that_fails_cleans_up_only_its_own_file() {
    for swap in [false, true] {
        let app = App::started().await;
        let t = app.track("a", "Song");
        let saving = app.dir.path().join("data/saving");
        app.engine.watch_download_files(move |step, path| {
            if step == FileStep::Write {
                // The copy can't be made any more.
                for f in files(&saving) {
                    let _ = std::fs::remove_file(saving.join(f));
                }
                if swap {
                    std::fs::remove_file(path).unwrap();
                    std::fs::write(path, MINE).unwrap();
                }
            }
        });
        assert!(app.engine.save(&t.id).await.is_err());
        let all = files(&app.music());
        assert_eq!(mine_in(&app.music()), all.len(), "{all:?}");
        assert_eq!(all.is_empty(), !swap);
    }
}

#[tokio::test]
async fn a_file_swapped_in_before_a_song_is_deleted_goes_back() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    swap_at(&app, FileStep::MoveAside);
    app.engine.unsave(&t.id).await.unwrap();
    assert!(mine(&path));
    assert_eq!(
        files(&app.music()).len(),
        2,
        "and the one moved by the test"
    );
    assert!(app.engine.saved_tracks().is_empty());
}

#[tokio::test]
async fn a_file_that_cant_go_back_stays_beside_its_place() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    app.engine.watch_download_files(|step, path| match step {
        FileStep::MoveAside => std::fs::write(path, MINE).unwrap(),
        // And someone else has the name by then.
        FileStep::PutBack => std::fs::write(path, b"another").unwrap(),
        _ => {}
    });
    app.engine.unsave(&t.id).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"another");
    assert_eq!(mine_in(&app.music()), 1);
    assert_eq!(files(&app.music()).len(), 2);
}

#[tokio::test]
async fn a_file_swapped_in_after_the_check_isnt_deleted() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.save(&t).await;
    let seen = swap_at(&app, FileStep::Delete);
    app.engine.unsave(&t.id).await.unwrap();
    assert!(mine(seen.lock().unwrap().as_ref().unwrap()));
}

#[tokio::test]
async fn a_file_swapped_in_before_a_song_is_rewritten_stays() {
    let off = |app: &App| {
        let e = app.engine.clone();
        async move { e.set_download_extra(ExtraKind::Lyrics, false, true).await }
    };
    // Before the old file is moved aside: it isn't the song, so nothing is written.
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let seen = swap_at(&app, FileStep::MoveAside);
    off(&app).await.unwrap();
    until(|| seen.lock().unwrap().is_some()).await;
    // It is moved aside, looked at, and put back.
    until(|| mine(&path) && app.engine.saved_tracks().is_empty()).await;

    // Before the new one is made, or while it is written: the song takes another name.
    for (step, strict) in [
        (FileStep::Name, true),
        (FileStep::Create, false),
        (FileStep::Write, false),
    ] {
        let app = App::started().await;
        if !strict {
            app.engine.without_strict_renames();
        }
        let t = app.track("a", "Song");
        let path = app.save(&t).await;
        swap_at(&app, step);
        off(&app).await.unwrap();
        app.rewritten().await;
        assert!(mine(&path), "{step:?}");
        let new = app.music().join("Singer - Song (2).opus");
        assert_eq!(tag(&new).get_string(ItemKey::Lyrics), None);
        assert_eq!(digest(&new), original());
        assert_eq!(app.engine.saved_tracks(), [t.id]);
    }

    // Before the old file is deleted.
    let app = App::started().await;
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let seen = swap_at(&app, FileStep::Delete);
    off(&app).await.unwrap();
    app.rewritten().await;
    assert!(mine(seen.lock().unwrap().as_ref().unwrap()));
    assert_eq!(digest(&path), original());
}

#[tokio::test]
async fn checking_a_folder_never_costs_a_file() {
    for step in [
        FileStep::Create,
        FileStep::Write,
        FileStep::MoveAside,
        FileStep::Check,
        FileStep::Delete,
    ] {
        let app = App::started().await;
        let dir = app.dir.path().join("Picked/Xendale");
        let seen = swap_at(&app, step);
        let _ = app.engine.set_download_folder(Some(dir.clone())).await;
        assert!(seen.lock().unwrap().is_some());
        assert_eq!(mine_in(&dir), 1, "{step:?}: {:?}", files(&dir));
    }
}

#[tokio::test]
async fn a_moved_songs_old_place_is_checked_at_the_last_moment() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let old = app.save(&t).await;
    let other = app.dir.path().join("Other/Xendale");
    let from = old.clone();
    let once = AtomicBool::new(false);
    app.engine.watch_download_files(move |step, path| {
        if step == FileStep::MoveAside && path == from && !once.swap(true, SeqCst) {
            std::fs::write(path, MINE).unwrap();
        }
    });
    app.engine
        .set_download_folder(Some(other.clone()))
        .await
        .unwrap();
    until(|| other.join("Singer - Song.opus").exists()).await;
    until(|| app.engine.downloads_status().moving.is_none()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(mine(&old));
    assert_eq!(app.engine.saved_tracks(), [t.id]);
}

// ---- a killed app ----------------------------------------------------------------

/// Stops the app at the `n`th change to a shared file: nothing after it happens.
/// Returns whether there were that many.
fn kill_at(app: &App, n: usize) -> Arc<AtomicBool> {
    let (killed, count) = (Arc::<AtomicBool>::default(), AtomicUsize::new(0));
    let k = killed.clone();
    app.engine.watch_download_files(move |_, _| {
        if count.fetch_add(1, SeqCst) >= n {
            k.store(true, SeqCst);
            panic!("killed (part of the test)");
        }
    });
    killed
}

/// Songs in a folder, leaving out empty files, which nothing shows to be the app's.
fn songs(dir: &Path) -> Vec<String> {
    let mut all = files(dir);
    all.retain(|f| std::fs::metadata(dir.join(f)).is_ok_and(|m| m.len() > 0));
    all
}

/// What `all` lists once it has had `n` entries for a while, or after a few seconds.
async fn settles_at(n: usize, all: impl Fn() -> Vec<String>) -> Vec<String> {
    let mut steady = 0;
    for _ in 0..500 {
        steady = if all().len() == n { steady + 1 } else { 0 };
        if steady == 25 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    all()
}

async fn kill_during(job: &str, strict: bool) {
    for n in 0.. {
        let mut app = App::started().await;
        let t = app.track("a", "Song");
        let other = app.dir.path().join("Other/Xendale");
        if job != "save" {
            app.save(&t).await;
        }
        if !strict {
            app.engine.without_strict_renames();
        }
        let killed = kill_at(&app, n);
        match job {
            "save" => {
                let _ = app.engine.save(&t.id).await;
            }
            "rewrite" => {
                app.engine
                    .set_download_extra(ExtraKind::Lyrics, false, true)
                    .await
                    .unwrap();
            }
            "move" => {
                let _ = app.engine.set_download_folder(Some(other.clone())).await;
            }
            _ => {
                let _ = app.engine.unsave(&t.id).await;
            }
        }
        match job {
            // These go on in the background.
            "rewrite" => until(|| killed.load(SeqCst) || app.nothing_to_rewrite()).await,
            "move" => {
                let old = app.music();
                until(|| killed.load(SeqCst) || songs(&old).is_empty()).await;
            }
            "save" => until(|| killed.load(SeqCst) || app.has_its_extras(&t.id)).await,
            _ => {}
        }
        // Two copies of the app never run at once, so this one has to be done by now.
        let was_killed = killed.load(SeqCst);
        app.reopen_strict(strict);
        let folders = [app.music(), other];
        let all = || folders.iter().flat_map(|f| songs(f)).collect::<Vec<_>>();
        // The start clears up in the background. Slow machines need longer for it.
        let left = settles_at(usize::from(job != "remove"), all).await;
        let about = format!("{job}, killed at change {n}: {left:?}");
        if job == "remove" {
            assert!(left.is_empty(), "{about}");
        } else {
            // A save that was stopped may be gone, but saving again works.
            let path = app.save(&t).await;
            assert_eq!(digest(&path), original(), "{about}");
            let left = settles_at(1, all).await;
            assert_eq!(left.len(), 1, "{about}, then {left:?}");
            assert_eq!(app.engine.saved_tracks(), std::slice::from_ref(&t.id));
            if job == "rewrite" {
                app.rewritten().await;
                assert_eq!(tag(&path).get_string(ItemKey::Lyrics), None, "{about}");
            }
        }
        if !was_killed {
            assert!(n > 1, "{job} was never stopped");
            break;
        }
    }
}

#[tokio::test]
async fn a_save_killed_at_any_change_leaves_nothing_behind() {
    tokio::join!(kill_during("save", true), kill_during("save", false));
}

#[tokio::test]
async fn a_rewrite_killed_at_any_change_keeps_one_whole_song() {
    tokio::join!(kill_during("rewrite", true), kill_during("rewrite", false));
}

#[tokio::test]
async fn a_move_killed_at_any_change_keeps_one_whole_song() {
    tokio::join!(kill_during("move", true), kill_during("move", false));
}

#[tokio::test]
async fn a_removal_killed_at_any_change_is_finished() {
    tokio::join!(kill_during("remove", true), kill_during("remove", false));
}

/// A job an app that was killed left behind.
fn leave_job(app: &App, does: serde_json::Value) {
    let jobs = serde_json::json!([{ "id": "1", "does": does }]);
    app.engine
        .library()
        .set_setting("downloads.jobs", &jobs)
        .unwrap();
}

/// Waits until a start has settled every open job.
async fn no_jobs(app: &App) {
    let lib = app.engine.library();
    until(|| {
        let jobs = lib.setting::<Vec<serde_json::Value>>("downloads.jobs");
        jobs.unwrap().unwrap_or_default().is_empty()
    })
    .await;
}

#[tokio::test]
async fn a_start_leaves_what_it_cant_be_sure_of_and_saves_the_song_elsewhere() {
    // Someone else's, empty, only the container's first bytes, and half of the copy.
    for there in 0..4 {
        let mut app = App::started().await;
        let t = app.track("a", "Song");
        let song = app.save(&t).await;
        let b = app.track("b", "Other");
        let to = app.music().join("Singer - Other.opus");
        let whole = std::fs::read(&song).unwrap();
        let there = [MINE, &b""[..], &b"OggS"[..], &whole[..whole.len() / 2]][there];
        let work = app.dir.path().join("data/saving/half.opus");
        std::fs::write(&work, &whole).unwrap();
        std::fs::write(&to, there).unwrap();
        let publish = serde_json::json!({ "Publish": {
            "to": to, "work": work, "track": b, "audio": original(), "save": "opus",
        }});
        leave_job(&app, publish.clone());
        app.reopen();
        until(|| app.engine.saved_tracks().contains(&b.id)).await;
        until(|| !work.exists()).await;
        assert_eq!(std::fs::read(&to).unwrap(), there);
        let new = app.music().join("Singer - Other (2).opus");
        assert_eq!(app.save(&b).await, new);
        assert_eq!(std::fs::read(&new).unwrap(), whole);

        // Nothing left to make it from: the file still stays.
        app.engine.unsave(&b.id).await.unwrap();
        leave_job(&app, publish);
        app.reopen();
        no_jobs(&app).await;
        assert_eq!(std::fs::read(&to).unwrap(), there);
        assert_eq!(app.engine.saved_tracks(), [t.id]);
    }
}

/// An unfinished copy goes only if it holds nothing but the beginning of the app's own
/// private file, whatever its name.
#[tokio::test]
async fn a_start_takes_an_unfinished_copy_only_if_all_of_it_is_the_apps() {
    let mut app = App::started().await;
    let t = app.track("a", "Song");
    let whole = std::fs::read(app.save(&t).await).unwrap();
    let half = &whole[..whole.len() / 2];
    let edited = [half, b"edited"].concat();
    let longer = [&whole[..], b"more"].concat();
    let work = app.dir.path().join("data/saving/half.opus");
    let temp = app.music().join("xendale-0123.opus");
    for (there, has_work, goes) in [
        (half, true, true),
        (&whole[..], true, true),
        (b"", true, true),
        (MINE, true, false),
        (&edited, true, false),
        (&longer, true, false),
        // Nothing to compare it with.
        (half, false, false),
        (&whole[..], false, false),
    ] {
        for does in ["Publish", "Try"] {
            if has_work {
                std::fs::write(&work, &whole).unwrap();
            }
            std::fs::write(&temp, there).unwrap();
            let to = app.music().join("Singer - Song (3).opus");
            leave_job(
                &app,
                serde_json::json!({ does: {
                    "temp": temp, "to": to, "work": work, "track": t, "audio": original(),
                    "save": "opus",
                }}),
            );
            app.reopen();
            no_jobs(&app).await;
            until(|| !work.exists()).await;
            let about = format!("{does}, {} bytes, {has_work}", there.len());
            assert_eq!(!temp.exists(), goes, "{about}");
            if !goes {
                assert_eq!(std::fs::read(&temp).unwrap(), there, "{about}");
                std::fs::remove_file(&temp).unwrap();
            }
            assert_eq!(files(&app.music()), ["Singer - Song.opus"], "{about}");
        }
    }
}

#[tokio::test]
async fn a_strangers_file_under_a_moved_files_name_goes_back() {
    let mut app = App::started().await;
    let m = app.music();
    std::fs::create_dir_all(&m).unwrap();
    let to = m.join("Singer - Other.opus");
    let aside = m.join("Other xendale-1.opus");
    std::fs::write(&aside, MINE).unwrap();
    leave_job(
        &app,
        serde_json::json!({ "Delete": {
            "path": to, "aside": aside, "audio": original(),
        }}),
    );
    app.reopen();
    until(|| mine(&to) && !aside.exists()).await;
}

#[tokio::test]
async fn a_second_copy_nobody_asked_to_delete_stays() {
    for save in [Some("opus"), None] {
        let app = App::started().await;
        let t = app.track("a", "Song");
        let path = app.save(&t).await;
        let copy = app.music().join("Copy.opus");
        std::fs::copy(&path, &copy).unwrap();
        leave_job(
            &app,
            serde_json::json!({ "Publish": {
                "to": copy, "work": "/none", "track": t, "audio": original(), "save": save,
            }}),
        );
        no_changes(&app);
        app.save(&t).await;
        no_jobs(&app).await;
        assert!(copy.exists() && path.exists());
        assert_eq!(app.engine.saved_tracks(), [t.id]);
    }
}

/// What someone else may have put where the app was about to do something.
#[derive(Debug, Clone, Copy)]
enum Planted {
    Empty,
    SameStart,
    Half,
    WholeCopy,
}

/// The app is killed at its `n`th step, and someone else's file is at that path at the
/// next start. Returns whether there was such a step.
async fn kill_and_plant(job: &str, strict: bool, n: usize, plant: Planted) -> bool {
    let mut app = App::started().await;
    if !strict {
        app.engine.without_strict_renames();
    }
    let t = app.track("a", "Song");
    // The app finds out with this one that it can't rename. It goes, so that nothing more
    // happens after the kill.
    let b = app.track("b", "Other");
    let whole = std::fs::read(app.save(&b).await).unwrap();
    app.engine.unsave(&b.id).await.unwrap();
    if job != "save" {
        app.save(&t).await;
    }
    let other = app.dir.path().join("Other/Xendale");
    let at = Arc::new(std::sync::Mutex::new(None));
    let (a, count) = (at.clone(), AtomicUsize::new(0));
    app.engine.watch_download_files(move |step, path| {
        if count.fetch_add(1, SeqCst) >= n {
            let mut at = a.lock().unwrap_or_else(|e| e.into_inner());
            at.get_or_insert((step, path.to_owned()));
            drop(at);
            panic!("killed (part of the test)");
        }
    });
    let killed = || at.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let e = &app.engine;
    match job {
        "save" => drop(e.save(&t.id).await),
        "remove" => drop(e.unsave(&t.id).await),
        "move" => {
            let _ = e.set_download_folder(Some(other.clone())).await;
            let moved = || songs(&app.music()).is_empty();
            until(|| killed().is_some() || moved()).await;
        }
        _ => {
            e.set_download_extra(ExtraKind::Lyrics, false, true)
                .await
                .unwrap();
            until(|| killed().is_some() || app.nothing_to_rewrite()).await;
        }
    }
    let Some((step, path)) = killed() else {
        return false;
    };
    let random = path.to_string_lossy().contains("xendale-");
    let about = format!("{job}, {strict}, {step:?} of {path:?}, {plant:?}");
    let data = match plant {
        // A name proves nothing either. The file may be moved, but it is never deleted.
        _ if random => MINE,
        Planted::Empty => &[],
        Planted::SameStart => &whole[..4],
        Planted::Half => &whole[..whole.len() / 2],
        Planted::WholeCopy => &whole[..],
    };
    // A new file, not new content in the app's.
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, data).unwrap();
    app.reopen_strict(strict);
    no_jobs(&app).await;
    app.rewritten().await;
    until(|| app.engine.downloads_status().moving.is_none()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    if random {
        let kept = mine_in(&app.music()) + if other.exists() { mine_in(&other) } else { 0 };
        assert_eq!(kept, 1, "{about}");
    } else if let Planted::WholeCopy = plant {
        // The very song, at the song's own place, so it is taken for it: what the listener
        // asked for the song happens to it, and nothing else.
        match (job, step) {
            ("remove" | "move", FileStep::MoveAside) => {}
            ("rewrite", _) => assert_eq!(digest(&path), original(), "{about}"),
            _ => assert_eq!(std::fs::read(&path).unwrap(), data, "{about}"),
        }
    } else {
        assert_eq!(std::fs::read(&path).unwrap(), data, "{about}");
    }
    // The song can still be saved, or is still here.
    if job != "remove" {
        assert_eq!(digest(&app.save(&t).await), original(), "{about}");
    }
    true
}

async fn kill_and_plant_all(job: &str) {
    for strict in [true, false] {
        for plant in [
            Planted::Empty,
            Planted::SameStart,
            Planted::Half,
            Planted::WholeCopy,
        ] {
            let mut n = 0;
            while kill_and_plant(job, strict, n, plant).await {
                n += 1;
            }
            assert!(n > 1, "{job} was never stopped");
        }
    }
}

#[tokio::test]
async fn a_strangers_file_survives_a_save_killed_at_any_step() {
    kill_and_plant_all("save").await;
}

#[tokio::test]
async fn a_strangers_file_survives_a_rewrite_killed_at_any_step() {
    kill_and_plant_all("rewrite").await;
}

#[tokio::test]
async fn a_strangers_file_survives_a_move_killed_at_any_step() {
    kill_and_plant_all("move").await;
}

#[tokio::test]
async fn a_strangers_file_survives_a_removal_killed_at_any_step() {
    kill_and_plant_all("remove").await;
}

#[tokio::test]
async fn an_interrupted_save_waits_until_its_folder_can_be_read() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.break_writes(SAVE_STOPS[0]);
    assert!(app.engine.save(&t.id).await.is_err());
    app.mend_writes();
    let hidden = app.dir.path().join("unmounted");
    std::fs::rename(app.music(), &hidden).unwrap();
    std::fs::write(app.music(), b"blocked").unwrap();
    // Everything else goes on, privately, and doesn't forget the open job.
    app.engine.unsave(&app.track("x", "X").id).await.unwrap();
    let b = app.track("b", "Other");
    assert!(app.save(&b).await.starts_with(app.dir.path().join("data")));
    std::fs::remove_file(app.music()).unwrap();
    std::fs::rename(hidden, app.music()).unwrap();
    app.save(&t).await;
    assert_eq!(files(&app.music()), ["Singer - Song.opus"]);

    // The same with a folder that is simply not there.
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.break_writes(SAVE_STOPS[0]);
    assert!(app.engine.save(&t.id).await.is_err());
    app.mend_writes();
    let hidden = app.dir.path().join("unmounted");
    std::fs::rename(app.music(), &hidden).unwrap();
    app.engine.unsave(&app.track("x", "X").id).await.unwrap();
    std::fs::rename(hidden, app.music()).unwrap();
    // Given up by the listener meanwhile: it doesn't come back.
    app.engine.unsave(&t.id).await.unwrap();
    assert!(files(&app.music()).is_empty());
    assert!(app.engine.saved_tracks().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_changed_file_is_noticed_even_with_its_old_time() {
    let app = App::started().await;
    let t = app.track("a", "Song");
    let p = app.save(&t).await;
    let m = p.metadata().unwrap();
    std::fs::write(&p, vec![0; m.len() as usize]).unwrap();
    let f = std::fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(m.modified().unwrap()).unwrap();
    assert!(!app.engine.saved_tracks().contains(&t.id));
}

#[tokio::test]
async fn many_changed_files_dont_hold_up_the_list() {
    let app = App::started().await;
    let mut all = Vec::new();
    for n in 0..12 {
        let t = app.track(&format!("t{n}"), &format!("Song {n}"));
        all.push((app.save(&t).await, t.id));
    }
    // As after a restore: every file looks changed, and one is another file.
    for (p, _) in &all {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000))
            .unwrap();
    }
    // The oldest: last in the list, so beyond what is read at once.
    std::fs::write(&all[0].0, MINE).unwrap();
    assert_eq!(app.engine.saved_tracks().len(), 12, "not read yet");
    let mut changed = app.engine.downloads_changed();
    tokio::time::timeout(Duration::from_secs(10), changed.changed())
        .await
        .unwrap()
        .unwrap();
    let left = app.engine.saved_tracks();
    assert_eq!(left.len(), 11);
    assert!(!left.contains(&all[0].1));
}

/// Older Android versions, and some disks, can't promise not to replace a file.
#[tokio::test]
async fn without_strict_renames_nothing_is_lost_either() {
    // A file swapped in before a deletion can't safely go back, so it stays beside.
    let app = App::started().await;
    app.engine.without_strict_renames();
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    swap_at(&app, FileStep::MoveAside);
    app.engine.unsave(&t.id).await.unwrap();
    assert!(!path.exists());
    let left = files(&app.music());
    let kept = left.iter().find(|f| mine(&app.music().join(f))).unwrap();
    assert!(kept.starts_with("Singer - Song xendale-"), "{kept}");

    // A new version that can't be written: the song keeps its old one, under its name.
    let app = App::started().await;
    app.engine.without_strict_renames();
    let t = app.track("a", "Song");
    let path = app.save(&t).await;
    let saving = app.dir.path().join("data/saving");
    let once = AtomicBool::new(false);
    app.engine.watch_download_files(move |step, _| {
        if step == FileStep::Create && !once.swap(true, SeqCst) {
            for f in files(&saving) {
                std::fs::remove_file(saving.join(f)).unwrap();
            }
        }
    });
    app.engine
        .set_download_extra(ExtraKind::Lyrics, false, true)
        .await
        .unwrap();
    app.rewritten().await;
    assert_eq!(files(&app.music()), ["Singer - Song.opus"]);
    assert_eq!(digest(&path), original());
    assert_eq!(app.engine.saved_tracks(), [t.id]);
}

/// Changes one byte of the song in the cache, wherever it is.
fn damage_cache(app: &App) -> usize {
    let cache = app.dir.path().join("cache");
    let mut dirs = vec![cache];
    let mut n = 0;
    while let Some(dir) = dirs.pop() {
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = f.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|e| e == "webm" || e == "part") {
                let mut data = std::fs::read(&p).unwrap();
                let at = data.len() / 2;
                data[at] ^= 0x55;
                std::fs::write(&p, data).unwrap();
                n += 1;
            }
        }
    }
    n
}

#[tokio::test]
async fn a_song_damaged_in_the_cache_is_never_saved() {
    // Between two saves.
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.save(&t).await;
    app.engine.unsave(&t.id).await.unwrap();
    assert_eq!(damage_cache(&app), 1);
    assert_eq!(digest(&app.save(&t).await), original());

    // While the save waits for the lyrics, when the audio is there already.
    let app = App::started().await;
    let t = app.track("a", "Song");
    app.info.silent.store(true, SeqCst);
    let (e, id) = (app.engine.clone(), t.id.clone());
    let save = tokio::spawn(async move { e.save(&id).await });
    let mut n = 0;
    until(|| {
        let whole = std::fs::read_dir(app.dir.path().join("cache")).is_ok();
        whole && app.asked.load(SeqCst) > 0
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    n += damage_cache(&app);
    app.info.silent.store(false, SeqCst);
    let path = save.await.unwrap().unwrap();
    assert_eq!(n, 1);
    assert_eq!(digest(&path), original());
}

/// The app is killed at any step, and at the next start the folder isn't there (a card taken
/// out, access withdrawn). Nothing is given up, and once it is back everything is finished.
#[tokio::test]
async fn a_folder_that_is_gone_after_a_kill_costs_nothing() {
    for job in ["save", "rewrite", "remove"] {
        for strict in [true, false] {
            // All steps at once, as each may wait for the app to try again.
            let all = (0..16).map(|n| tokio::spawn(kill_and_hide(job, strict, n)));
            let mut stopped = 0;
            for one in all.collect::<Vec<_>>() {
                stopped += usize::from(one.await.unwrap());
            }
            assert!(
                (2..16).contains(&stopped),
                "{job} was stopped {stopped} times"
            );
        }
    }
}

async fn kill_and_hide(job: &str, strict: bool, n: usize) -> bool {
    let mut app = App::started().await;
    if !strict {
        app.engine.without_strict_renames();
    }
    let t = app.track("a", "Song");
    let keep = app.track("k", "Keep");
    app.save(&keep).await;
    if job != "save" {
        app.save(&t).await;
    }
    let killed = kill_at(&app, n);
    match job {
        "save" => drop(app.engine.save(&t.id).await),
        "remove" => drop(app.engine.unsave(&t.id).await),
        _ => {
            let e = &app.engine;
            e.set_download_extra(ExtraKind::Lyrics, false, false)
                .await
                .unwrap();
            let _ = e.set_download_extra(ExtraKind::Lyrics, false, true).await;
            until(|| killed.load(SeqCst) || app.nothing_to_rewrite()).await;
        }
    }
    if !killed.load(SeqCst) {
        return false;
    }
    let about = format!("{job}, strict {strict}, step {n}");
    let away = app.dir.path().join("away");
    std::fs::rename(app.music(), &away).unwrap();
    app.reopen_strict(strict);
    tokio::time::sleep(Duration::from_millis(150)).await;
    // What the app made in its place meanwhile is empty.
    if app.music().exists() {
        assert!(files(&app.music()).is_empty(), "{about}");
        std::fs::remove_dir_all(app.music()).unwrap();
    }
    std::fs::rename(&away, app.music()).unwrap();
    // The app itself comes back to a change the listener asked for.
    if job != "rewrite" {
        app.reopen_strict(strict);
    }
    no_jobs(&app).await;
    app.rewritten().await;
    assert!(app.engine.saved_tracks().contains(&keep.id), "{about}");
    assert_eq!(digest(&app.save(&keep).await), original(), "{about}");
    if job != "remove" {
        let path = app.save(&t).await;
        assert_eq!(digest(&path), original(), "{about}");
        assert!(app.engine.saved_tracks().contains(&t.id), "{about}");
        if job == "rewrite" {
            for t in [&t, &keep] {
                let lyrics = tag(&app.save(t).await);
                assert_eq!(lyrics.get_string(ItemKey::Lyrics), None, "{about}");
            }
        }
    } else {
        assert!(!app.engine.saved_tracks().contains(&t.id), "{about}");
    }
    true
}

/// A save is interrupted, and at the next start the storage is full for a while. Once there
/// is room the song is saved after all.
#[tokio::test]
async fn an_interrupted_save_survives_a_full_storage() {
    for strict in [true, false] {
        let mut app = App::started().await;
        if !strict {
            app.engine.without_strict_renames();
        }
        let (t, other) = (app.track("a", "Song"), app.track("b", "Other"));
        app.save(&other).await;
        let killed = kill_at(&app, 0);
        let _ = app.engine.save(&t.id).await;
        assert!(killed.load(SeqCst));

        (app.engine, app._cmds) = open(app.dir.path(), &app.origin);
        if !strict {
            app.engine.without_strict_renames();
        }
        app.engine.with_full_storage(true);
        app.engine.start_downloads(app.info.clone());
        tokio::time::sleep(Duration::from_millis(200)).await;
        // Making room works meanwhile.
        app.engine.unsave(&other.id).await.unwrap();
        assert!(app.engine.saved_tracks().is_empty());

        app.engine.with_full_storage(false);
        app.reopen_strict(strict);
        until(|| app.engine.saved_tracks() == [t.id.clone()]).await;
        assert_eq!(digest(&app.save(&t).await), original());
    }
}
