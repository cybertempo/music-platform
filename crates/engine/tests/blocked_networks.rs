//! Playing on a network the provider refuses: the engine with the real guard around a
//! fake provider.
#![allow(clippy::unwrap_used)]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{
    Connection, DataSaverMode, Engine, PlayerCommands, Registry, SAVER_MAX_KBPS, TroubleState,
};
use resolver_guard::{Control, Guard, MobileData};

const LEN: usize = 5_000;

fn stream() -> ResolvedStream {
    ResolvedStream {
        url: "https://example.invalid/a".into(),
        headers: vec![],
        codec: AudioCodec::Opus,
        container: Container::Webm,
        bitrate_kbps: Some(160),
        content_length: Some(LEN as u64),
        expires_at_unix_ms: None,
        fetch: FetchStrategy::RangeHeader { chunk_bytes: 1024 },
        loudness_db: None,
        resolved_by: "fake".into(),
    }
}

/// Refuses while `refuses`. Otherwise finds songs the player fetches itself.
#[derive(Default)]
struct Provider {
    refuses: AtomicBool,
    asked: AtomicU32,
}

#[async_trait]
impl StreamResolver for Provider {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        self.asked.fetch_add(1, SeqCst);
        if self.refuses.load(SeqCst) {
            return Err(Error::BlockedByProvider {
                retry_after_ms: None,
            });
        }
        Ok(ResolvedStream {
            fetch: FetchStrategy::Whole,
            ..stream()
        })
    }
}

#[derive(Default)]
struct Mobile {
    caps: Mutex<Vec<Option<u32>>>,
    fetched: Mutex<Vec<(u64, u64)>>,
}

#[async_trait]
impl MobileData for Mobile {
    async fn resolve(&self, _: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        self.caps.lock().unwrap().push(pref.max_bitrate_kbps);
        Ok(stream())
    }
    async fn fetch(&self, _: &ResolvedStream, start: u64, end: u64) -> Result<Vec<u8>> {
        self.fetched.lock().unwrap().push((start, end));
        Ok((start..=end).map(|b| b as u8).collect())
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

struct Rig {
    engine: Engine,
    cmds: PlayerCommands,
    provider: Arc<Provider>,
    mobile: Arc<Mobile>,
    control: Control,
    ids: Vec<QueueEntryId>,
    _dir: tempfile::TempDir,
}

impl Rig {
    /// On a Wi-Fi that is refused, with three songs queued.
    fn new(features: Features) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (provider, mobile) = (Arc::new(Provider::default()), Arc::new(Mobile::default()));
        provider.refuses.store(true, SeqCst);
        let control = Control::default();
        let resolver: Arc<dyn StreamResolver> = if features.has(Feature::BlockedNetworks) {
            Arc::new(Guard::new(
                provider.clone(),
                Some(mobile.clone()),
                control.clone(),
            ))
        } else {
            provider.clone()
        };
        let env = HostEnv {
            os: Os::Linux,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            cache_dir: dir.path().join("cache"),
            data_dir: dir.path().into(),
            music_root: dir.path().join("music"),
            library_dirs: vec![],
        };
        let reg = Registry::new()
            .with_features(features)
            .with_resolver(resolver)
            .unwrap();
        let (engine, cmds) = Engine::new(env, reg);
        let ids = engine.enqueue(vec![track("a"), track("b"), track("c")]);
        let rig = Self {
            engine,
            cmds,
            provider,
            mobile,
            control,
            ids,
            _dir: dir,
        };
        rig.network("Wi-Fi", "1");
        rig
    }

    fn network(&self, kind: &str, id: &str) {
        self.engine.set_connection(Connection {
            online: Some(kind != "none"),
            kind: kind.into(),
            id: id.into(),
        });
    }
    fn asked(&self) -> u32 {
        self.provider.asked.swap(0, SeqCst)
    }
    fn loaded(&mut self) -> Option<StreamLocation> {
        let mut last = None;
        while let Ok(c) = self.cmds.0.try_recv() {
            if let PlayerCommand::Load { location, .. } = c {
                last = Some(location);
            }
        }
        last
    }
}

/// The engine waits for a new network on its own clock, so this can't be a paused one.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(2_500)).await;
}

#[tokio::test(start_paused = true)]
async fn the_next_songs_do_not_ask_again_and_the_screens_know_until_when() {
    let mut r = Rig::new(Features::default());
    r.engine.play_entry(r.ids[0], 0).await.unwrap_err();
    assert_eq!(r.asked(), 2, "asked, and once more");
    let t = r.engine.trouble().borrow().clone().unwrap();
    assert_eq!((t.state, t.code), (TroubleState::Failed, "blocked"));
    assert!(t.next_at.is_some());
    for id in [r.ids[1], r.ids[2]] {
        let e = r.engine.play_entry(id, 0).await.unwrap_err();
        assert!(matches!(e, Error::BlockedByProvider { .. }));
    }
    assert_eq!(r.asked(), 0);
    assert!(r.loaded().is_none());
}

#[tokio::test(start_paused = true)]
async fn retry_always_asks_and_can_work() {
    let mut r = Rig::new(Features::default());
    r.engine.play_entry(r.ids[0], 0).await.unwrap_err();
    r.asked();
    r.engine.play_entry(r.ids[0], 0).await.unwrap_err();
    assert_eq!(r.asked(), 1, "once per press");
    r.provider.refuses.store(false, SeqCst);
    r.engine.play_entry(r.ids[0], 0).await.unwrap();
    assert!(r.loaded().is_some());
}

#[tokio::test]
async fn another_wifi_plays_the_refused_song_by_itself() {
    let mut r = Rig::new(Features::default());
    r.engine.play_entry(r.ids[0], 0).await.unwrap_err();
    r.provider.refuses.store(false, SeqCst);
    r.network("Wi-Fi", "1");
    settle().await;
    assert!(r.loaded().is_none(), "the same network isn't news");
    r.network("Wi-Fi", "2");
    settle().await;
    assert!(r.loaded().is_some());
}

#[tokio::test]
async fn another_wifi_does_not_undo_a_pause() {
    let mut r = Rig::new(Features::default());
    r.engine.play_entry(r.ids[0], 0).await.unwrap_err();
    r.engine.pause();
    r.provider.refuses.store(false, SeqCst);
    r.network("Wi-Fi", "2");
    settle().await;
    assert!(r.loaded().is_none());
}

#[tokio::test]
async fn mobile_data_carries_the_whole_song() {
    let mut r = Rig::new(Features::default());
    r.control.allow_mobile(true);
    r.engine.play_entry(r.ids[0], 0).await.unwrap();
    let Some(StreamLocation::Proxied { url, .. }) = r.loaded() else {
        panic!("not through the cache");
    };
    let got = reqwest::get(url).await.unwrap().bytes().await.unwrap();
    let want: Vec<u8> = (0..LEN).map(|b| b as u8).collect();
    assert_eq!(got, want);
    assert!(!r.mobile.fetched.lock().unwrap().is_empty());

    // It is all here now, so it plays again without any network.
    r.control.allow_mobile(false);
    r.engine.play_entry(r.ids[0], 0).await.unwrap();
    assert!(matches!(r.loaded(), Some(StreamLocation::File { .. })));
}

#[tokio::test]
async fn data_saver_counts_for_mobile_data_used_on_wifi() {
    for (mode, cap) in [
        (DataSaverMode::Off, None),
        (DataSaverMode::MobileData, Some(SAVER_MAX_KBPS)),
        (DataSaverMode::Always, Some(SAVER_MAX_KBPS)),
    ] {
        let r = Rig::new(Features::default());
        r.control.allow_mobile(true);
        r.engine.set_data_saver(mode).unwrap();
        r.engine.play_entry(r.ids[0], 0).await.unwrap();
        assert_eq!(r.mobile.caps.lock().unwrap()[0], cap, "{mode:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn saving_never_uses_mobile_data() {
    let r = Rig::new(Features::default());
    r.control.allow_mobile(true);
    assert!(r.engine.save(&"fake:a".parse().unwrap()).await.is_err());
    assert!(r.mobile.fetched.lock().unwrap().is_empty());
}

#[tokio::test]
async fn switched_off_everything_is_as_before() {
    let mut r = Rig::new(Features::default().without(Feature::BlockedNetworks));
    for id in r.ids.clone() {
        r.engine.play_entry(id, 0).await.unwrap_err();
        assert_eq!(r.asked(), 2);
    }
    r.provider.refuses.store(false, SeqCst);
    r.network("Wi-Fi", "2");
    settle().await;
    assert!(r.loaded().is_none());
}
