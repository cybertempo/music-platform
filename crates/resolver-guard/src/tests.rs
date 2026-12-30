use super::*;
use music_core::{AudioCodec, Container, UnavailableReason};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};

/// Answers with whatever `answer` says now and counts how often it was asked.
struct Net {
    answer: Mutex<Result<()>>,
    asked: AtomicU32,
    gate: Option<tokio::sync::Notify>,
}

impl Net {
    fn new(answer: Result<()>) -> Arc<Self> {
        Arc::new(Self {
            answer: Mutex::new(answer),
            asked: AtomicU32::new(0),
            gate: None,
        })
    }
    fn says(&self, a: Result<()>) {
        *self.answer.lock().unwrap() = a;
    }
    fn asked(&self) -> u32 {
        self.asked.swap(0, SeqCst)
    }
    async fn reply(&self) -> Result<ResolvedStream> {
        self.asked.fetch_add(1, SeqCst);
        if let Some(g) = &self.gate {
            g.notified().await;
        }
        self.answer
            .lock()
            .unwrap()
            .clone()
            .map(|()| ResolvedStream {
                url: "https://example.invalid/a".into(),
                headers: vec![],
                codec: AudioCodec::Opus,
                container: Container::Webm,
                bitrate_kbps: Some(160),
                content_length: Some(3),
                expires_at_unix_ms: None,
                fetch: FetchStrategy::YOUTUBE,
                loudness_db: None,
                resolved_by: "net".into(),
            })
    }
}

#[async_trait]
impl StreamResolver for Net {
    fn id(&self) -> &str {
        "net"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        self.reply().await
    }
}

struct Mobile(Arc<Net>);
#[async_trait]
impl MobileData for Mobile {
    async fn resolve(&self, _: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let mut s = self.0.reply().await?;
        s.bitrate_kbps = pref.max_bitrate_kbps.or(s.bitrate_kbps);
        Ok(s)
    }
    async fn fetch(&self, _: &ResolvedStream, start: u64, end: u64) -> Result<Vec<u8>> {
        Ok(vec![7; (end - start + 1) as usize])
    }
}

struct Rig {
    wifi: Arc<Net>,
    mobile: Arc<Net>,
    guard: Arc<Guard>,
    control: Control,
    now: Arc<AtomicU64>,
}

const M: u64 = 60_000;

fn rig_with(wifi: Arc<Net>) -> Rig {
    let now = Arc::new(AtomicU64::new(1_000_000_000));
    let clock = now.clone();
    let control = Control::with_clock(move || clock.load(SeqCst));
    let mobile = Net::new(Ok(()));
    let guard = Arc::new(Guard::new(
        wifi.clone(),
        Some(Arc::new(Mobile(mobile.clone()))),
        control.clone(),
    ));
    let r = Rig {
        wifi,
        mobile,
        guard,
        control,
        now,
    };
    r.network("Wi-Fi");
    r
}

fn rig() -> Rig {
    rig_with(Net::new(Err(refused(None))))
}

impl Rig {
    fn network(&self, kind: &str) {
        self.guard.hint(NetworkHint::Changed { kind });
    }
    fn later(&self, ms: u64) {
        self.now.fetch_add(ms, SeqCst);
    }
    async fn look_up(&self, listening: bool) -> Result<ResolvedStream> {
        let pref = AudioPreference {
            listening,
            ..AudioPreference::default()
        };
        self.guard
            .resolve(&"ytmusic:abc".parse().unwrap(), &pref)
            .await
    }
    /// The wait it answers with, in minutes. 0: refused, but worth a second try.
    async fn wait(&self) -> u64 {
        match self.look_up(true).await {
            Err(Error::BlockedByProvider { retry_after_ms }) => retry_after_ms.unwrap_or(0) / M,
            other => panic!("not refused: {other:?}"),
        }
    }
    fn status(&self) -> Status {
        *self.control.status().borrow()
    }
}

#[tokio::test]
async fn a_refused_network_is_asked_less_and_less_often() {
    let r = rig();
    assert_eq!(r.wait().await, 0, "one refusal may be a hiccup");
    assert_eq!(r.wait().await, 2);
    assert_eq!(r.wifi.asked(), 2);
    for (over, next) in [(2, 5), (5, 15), (15, 30), (30, 30), (30, 30)] {
        r.later(over * M - 1);
        for _ in 0..5 {
            assert_eq!(r.wait().await, 0, "under a minute left");
        }
        assert_eq!(r.wifi.asked(), 0, "nobody asks while it waits");
        r.later(1);
        assert_eq!(r.wait().await, next);
        assert_eq!(r.wifi.asked(), 1, "one refusal is enough now");
    }
}

#[tokio::test]
async fn it_answers_again_and_all_is_forgotten() {
    let r = rig();
    r.wait().await;
    r.wait().await;
    assert_eq!(r.status().ask_again_at, Some(1_000_000_000 + 2 * M));
    r.later(2 * M);
    r.wifi.says(Ok(()));
    r.look_up(true).await.unwrap();
    assert_eq!(r.status(), Status::default());
    r.wifi.says(Err(refused(None)));
    assert_eq!(r.wait().await, 0);
    assert_eq!(r.wait().await, 2, "from the start again");
}

#[tokio::test]
async fn refusals_far_apart_are_hiccups() {
    let r = rig();
    for _ in 0..4 {
        assert_eq!(r.wait().await, 0);
        r.later(2 * M);
    }
    assert_eq!(r.wifi.asked(), 4);
}

#[tokio::test]
async fn another_network_is_asked_at_once() {
    let r = rig();
    r.wait().await;
    r.wait().await;
    r.wifi.asked();
    r.network("Wi-Fi");
    assert_eq!(r.status(), Status::default());
    r.wifi.says(Ok(()));
    r.look_up(true).await.unwrap();
    assert_eq!(r.wifi.asked(), 1);
}

#[tokio::test]
async fn the_last_networks_answer_is_not_held_against_the_new_one() {
    let mut net = Arc::into_inner(Net::new(Err(refused(None)))).unwrap();
    net.gate = Some(tokio::sync::Notify::new());
    let r = Arc::new(rig_with(Arc::new(net)));
    let slow: Vec<_> = (0..2)
        .map(|_| {
            let r = r.clone();
            tokio::spawn(async move { r.look_up(true).await })
        })
        .collect();
    while r.wifi.asked.load(SeqCst) < 2 {
        tokio::task::yield_now().await;
    }
    r.network("Wi-Fi");
    r.wifi.gate.as_ref().unwrap().notify_waiters();
    for s in slow {
        s.await.unwrap().unwrap_err();
    }
    assert_eq!(r.status().ask_again_at, None);
}

#[tokio::test]
async fn retry_asks_once_and_keeps_the_wait() {
    let r = rig();
    r.wait().await;
    r.wait().await;
    r.wifi.asked();
    r.later(M);
    r.guard.hint(NetworkHint::AskAgain);
    assert_eq!(r.wait().await, 1, "a refused Retry doesn't make it longer");
    assert_eq!(r.wait().await, 1);
    assert_eq!(r.wifi.asked(), 1);
}

#[tokio::test]
async fn a_clock_set_back_does_not_block_for_days() {
    let r = rig();
    r.wait().await;
    r.wait().await;
    r.wifi.asked();
    r.now.fetch_sub(500 * M, SeqCst);
    r.wait().await;
    assert_eq!(r.wifi.asked(), 1);
}

#[tokio::test]
async fn other_errors_are_none_of_its_business() {
    let r = rig();
    let gone = Error::Unavailable {
        reason: UnavailableReason::Removed,
    };
    r.wifi.says(Err(gone.clone()));
    r.control.allow_mobile(true);
    for _ in 0..5 {
        r.look_up(true).await.unwrap_err();
    }
    assert_eq!((r.wifi.asked(), r.mobile.asked()), (5, 0));
}

#[tokio::test]
async fn mobile_data_only_when_allowed_and_only_to_listen() {
    let r = rig();
    r.look_up(true).await.unwrap_err();
    assert_eq!(r.mobile.asked(), 0, "off until the listener allows it");
    r.control.allow_mobile(true);
    r.look_up(false).await.unwrap_err();
    assert_eq!(r.mobile.asked(), 0, "never to save songs");
    let s = r.look_up(true).await.unwrap();
    assert!(matches!(s.fetch, FetchStrategy::Resolver { .. }));
    assert!(r.status().over_mobile);
    assert_eq!(r.guard.fetch(&s, 0, 2).await.unwrap(), [7; 3]);
    // Taken back in the middle of the song.
    r.control.allow_mobile(false);
    r.guard.fetch(&s, 0, 2).await.unwrap_err();
    assert!(!r.status().over_mobile);
}

#[tokio::test]
async fn songs_over_mobile_data_keep_to_the_smaller_cap() {
    let r = rig();
    r.control.allow_mobile(true);
    r.look_up(true).await.unwrap();
    for (all, mobile, used) in [
        (None, None, 160),
        (None, Some(96), 96),
        (Some(64), Some(96), 64),
        (Some(128), None, 128),
    ] {
        let pref = AudioPreference {
            listening: true,
            max_bitrate_kbps: all,
            mobile_max_kbps: mobile,
            ..AudioPreference::default()
        };
        let track = "ytmusic:abc".parse().unwrap();
        let s = r.guard.resolve(&track, &pref).await.unwrap();
        assert_eq!(s.bitrate_kbps, Some(used));
    }
}

#[tokio::test]
async fn no_mobile_data_behind_a_vpn_or_when_it_is_the_network() {
    for kind in ["Wi-Fi + VPN", "mobile data", "VPN", "none", "other"] {
        let r = rig();
        r.control.allow_mobile(true);
        r.network(kind);
        r.look_up(true).await.unwrap_err();
        assert_eq!(r.mobile.asked(), 0, "{kind}");
    }
}

#[tokio::test]
async fn a_vpn_turned_on_during_the_song_ends_the_transfer() {
    let r = rig();
    r.control.allow_mobile(true);
    let s = r.look_up(true).await.unwrap();
    r.network("Wi-Fi + VPN");
    r.guard.fetch(&s, 0, 2).await.unwrap_err();
}

#[tokio::test]
async fn mobile_data_that_does_not_work_is_left_alone_for_a_minute() {
    let r = rig();
    r.control.allow_mobile(true);
    r.mobile.says(Err(Error::Offline));
    r.wait().await;
    r.wait().await;
    assert_eq!(r.mobile.asked(), 1);
    r.later(M);
    r.mobile.says(Ok(()));
    r.look_up(true).await.unwrap();
}
