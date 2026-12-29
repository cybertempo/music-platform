//! A step decided earlier must not undo what the listener chose since: whatever is slow
//! (a lookup, a fetch, a task that hasn't run yet) changes nothing once it is out of date.
#![allow(clippy::unwrap_used)]
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{EndBehaviour, Engine, PlayerCommands, Registry};

fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n,
        "artists": [{"id": format!("fake:by-{n}"), "name": format!("By {n}")}],
        "album": null, "duration_ms": null, "track_number": null, "disc_number": null,
        "year": null, "isrc": null, "artwork": [], "bpm": null, "loudness_db": null,
        "explicit": false
    }))
    .unwrap()
}

fn ids(names: &[&str]) -> Vec<TrackId> {
    names.iter().map(|n| track(n).id).collect()
}

fn pid(n: &str) -> PlaylistId {
    format!("fake:{n}").parse().unwrap()
}

/// Lookups named here wait until the gate opens.
#[derive(Default)]
struct Gate {
    slow: Mutex<HashSet<String>>,
    waiting: AtomicBool,
}

impl Gate {
    fn close(&self, names: &[&str]) {
        *self.slow.lock().unwrap() = names.iter().map(|n| n.to_string()).collect();
        self.waiting.store(false, SeqCst);
    }

    fn open(&self) {
        self.slow.lock().unwrap().clear();
    }

    async fn pass(&self, name: &str) {
        while self.slow.lock().unwrap().contains(name) {
            self.waiting.store(true, SeqCst);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

struct Resolver(Arc<Gate>);

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, id: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        self.0.pass(id.local()).await;
        if id.local().starts_with("gone") {
            return Err(Error::Unavailable {
                reason: UnavailableReason::Other,
            });
        }
        Ok(ResolvedStream {
            url: format!("https://example.invalid/{}", id.local()),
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

struct Source {
    id: SourceId,
    gate: Arc<Gate>,
}

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.id
    }
    fn display_name(&self) -> &str {
        "Fake"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            radio: true,
            playlists: true,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        self.gate.pass(&format!("info {}", id.local())).await;
        Ok(track(id.local()))
    }
    async fn radio(&self, _: &TrackId, _: Option<&Continuation>) -> Result<Page<Track>> {
        self.gate.pass("radio").await;
        Ok(Page::last(vec![track("r1"), track("r2"), track("r3")]))
    }
    async fn playlist(&self, id: &PlaylistId) -> Result<Playlist> {
        Ok(Playlist {
            id: id.clone(),
            title: id.local().into(),
            owner: None,
            description: None,
            track_count: None,
            artwork: vec![],
            revision: None,
        })
    }
    async fn playlist_tracks(
        &self,
        id: &PlaylistId,
        _: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        self.gate.pass("list").await;
        let n = id.local();
        Ok(Page::last(vec![
            track(&format!("{n}1")),
            track(&format!("{n}2")),
        ]))
    }
}

struct App {
    e: Engine,
    cmds: PlayerCommands,
    gate: Arc<Gate>,
    sent: Vec<PlayerCommand>,
}

fn open(dir: &Path) -> App {
    let gate = Arc::new(Gate::default());
    let reg = Registry::new()
        .with_features(Feature::ALL.iter().copied().collect())
        .with_resolver(Arc::new(Resolver(gate.clone())))
        .unwrap()
        .with_source(Arc::new(Source {
            id: SourceId::new("fake").unwrap(),
            gate: gate.clone(),
        }))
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
    let (e, cmds) = Engine::new(env, reg);
    App {
        e,
        cmds,
        gate,
        sent: vec![],
    }
}

/// Keeps every task the engine starts from running until dropped. There is one runtime for
/// all tests, so only one of them may hold it.
struct Held(#[allow(dead_code)] Vec<std::sync::mpsc::Sender<()>>);

fn hold_workers() -> Held {
    let (tx, rx) = std::sync::mpsc::channel();
    let releases = (0..2).map(|_| {
        let (send, recv) = std::sync::mpsc::channel::<()>();
        let signal = tx.clone();
        music_engine::runtime::spawn(async move {
            signal.send(()).unwrap();
            let _ = recv.recv_timeout(Duration::from_secs(5));
        });
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        send
    });
    Held(releases.collect())
}

impl App {
    async fn play(&self, names: &[&str]) {
        self.e.play_tracks(&ids(names), 0).await.unwrap();
    }

    fn entry(&self, title: &str) -> QueueEntryId {
        let q = self.e.queue_snapshot();
        q.entries
            .iter()
            .find(|e| e.track.title == title)
            .unwrap()
            .id
    }

    fn current(&self) -> QueueEntryId {
        self.e.queue_snapshot().current.unwrap()
    }

    fn now(&self) -> String {
        let q = self.e.queue_snapshot();
        let e = q.entries.iter().find(|e| Some(e.id) == q.current);
        e.unwrap().track.title.clone()
    }

    async fn blocked(&self) {
        for _ in 0..2_000 {
            // First, so that what was just spawned runs up to its first wait.
            tokio::time::sleep(Duration::from_millis(1)).await;
            if self.gate.waiting.load(SeqCst) {
                return;
            }
        }
        panic!("nothing is waiting");
    }

    async fn settle(&mut self) {
        tokio::time::sleep(Duration::from_millis(60)).await;
        self.sent
            .extend(std::iter::from_fn(|| self.cmds.0.try_recv().ok()));
    }

    /// What the player has now, and whether it makes a sound.
    fn heard(&self) -> Option<(QueueEntryId, bool)> {
        let mut now = None;
        for c in &self.sent {
            now = match (c, now) {
                (
                    PlayerCommand::Load {
                        entry, autoplay, ..
                    },
                    _,
                ) => Some((*entry, *autoplay)),
                (PlayerCommand::Stop, _) => None,
                (PlayerCommand::Pause, Some((e, _))) => Some((e, false)),
                (PlayerCommand::Play, Some((e, _))) => Some((e, true)),
                (_, now) => now,
            };
        }
        now
    }
}

/// What was decided first. Each leaves something slow behind.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Earlier {
    PlayTheSongThatWaits,
    RemoveTheSong,
    TapAQueueRow,
    TapACollection,
    LookUpACollection,
    Next,
    Previous,
    NextIntoRadio,
    EndIntoRadio,
    EndIntoAFallback,
    SkipAnUnplayableSong,
    RetryAfterAnError,
    StartAMoment,
    LookUpAMoment,
}
use Earlier::*;

const EARLIER: [Earlier; 14] = [
    PlayTheSongThatWaits,
    RemoveTheSong,
    TapAQueueRow,
    TapACollection,
    LookUpACollection,
    Next,
    Previous,
    NextIntoRadio,
    EndIntoRadio,
    EndIntoAFallback,
    SkipAnUnplayableSong,
    RetryAfterAnError,
    StartAMoment,
    LookUpAMoment,
];

/// Runs `step` until it waits for something slow. With `Held`, not even its first task
/// has started.
async fn begin(a: &App, step: Earlier) -> Option<Held> {
    let e = a.e.clone();
    let go = |f: std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send>>| {
        tokio::spawn(f);
    };
    let ended = |a: &App| {
        let entry = a.current();
        let e = a.e.clone();
        go(Box::pin(async move {
            e.on_player_event(PlayerEvent::Ended { entry }).await
        }));
    };
    let end_with = |end: EndBehaviour| {
        a.e.edit_queue(|q| q.set_end_behaviour(None, end)).unwrap();
    };
    match step {
        PlayTheSongThatWaits => {
            a.play(&["a", "b", "c"]).await;
            // The current song goes while nothing plays, so `b` waits.
            a.e.edit_queue(|q| q.clear(None)).unwrap();
            a.e.enqueue(["b", "c"].map(track).to_vec());
            assert_eq!(a.now(), "b");
            let held = hold_workers();
            a.e.resume();
            return Some(held);
        }
        RemoveTheSong => {
            a.play(&["a", "b", "c"]).await;
            let held = hold_workers();
            let current = a.current();
            a.e.edit_queue(|q| q.remove(None, current)).unwrap();
            return Some(held);
        }
        TapAQueueRow => {
            // Before the song after it is looked up ahead.
            a.gate.close(&["b"]);
            a.play(&["a", "b", "c"]).await;
            let b = a.entry("b");
            go(Box::pin(async move { e.play_entry(b, 0).await }));
        }
        TapACollection | LookUpACollection => {
            a.play(&["a", "b", "c"]).await;
            a.gate.close(if step == TapACollection {
                &["n1"]
            } else {
                &["info n2"]
            });
            go(Box::pin(async move {
                e.play_tracks(&ids(&["n1", "n2"]), 0).await
            }));
        }
        Next => {
            // Before the song after it is looked up ahead.
            a.gate.close(&["b"]);
            a.play(&["a", "b", "c"]).await;
            go(Box::pin(async move { e.next().await }));
        }
        Previous => {
            a.play(&["a", "b", "c"]).await;
            a.e.next().await.unwrap();
            a.gate.close(&["a"]);
            go(Box::pin(async move { e.previous().await }));
        }
        NextIntoRadio | EndIntoRadio => {
            a.gate.close(&["radio"]);
            a.play(&["a"]).await;
            end_with(EndBehaviour::Radio);
            if step == EndIntoRadio {
                ended(a);
            } else {
                go(Box::pin(async move { e.next().await }));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        EndIntoAFallback => {
            a.gate.close(&["list"]);
            a.play(&["a"]).await;
            end_with(EndBehaviour::Fallback(pid("F")));
            ended(a);
        }
        SkipAnUnplayableSong => {
            a.gate.close(&["gone1"]);
            a.play(&["a", "gone1", "gone2", "c"]).await;
            ended(a);
        }
        RetryAfterAnError => {
            a.play(&["a", "b"]).await;
            a.gate.close(&["a"]);
            let entry = a.current();
            go(Box::pin(async move {
                e.on_player_event(PlayerEvent::Error {
                    entry: Some(entry),
                    kind: PlayerErrorKind::Network,
                    message: String::new(),
                })
                .await
            }));
        }
        StartAMoment | LookUpAMoment => {
            a.play(&["a", "b"]).await;
            a.gate.close(if step == StartAMoment {
                &["s1"]
            } else {
                &["info s2"]
            });
            go(Box::pin(async move {
                e.start_moment_from_songs(&ids(&["s1", "s2"])).await
            }));
        }
    }
    a.blocked().await;
    None
}

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path());
    (dir, a)
}

/// Holding the workers would hold up the other tests here.
static ALONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn nothing_undoes_what_the_listener_chose_since() {
    let _alone = ALONE.lock().await;
    for step in EARLIER {
        // A new collection.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.play(&["z1", "z2"]).await;
        drop(held);
        a.gate.open();
        a.settle().await;
        assert_eq!(a.now(), "z1", "{step:?}, then a collection");
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, collection");

        // A moment.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.e.start_moment_from_songs(&ids(&["m1", "m2"]))
            .await
            .unwrap();
        drop(held);
        a.gate.open();
        a.settle().await;
        assert_eq!(a.now(), "m1", "{step:?}, then a moment");
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, moment");

        // Pause. What was chosen still comes, without a sound.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.e.pause();
        drop(held);
        a.gate.open();
        a.settle().await;
        assert_eq!(
            a.heard(),
            Some((a.current(), false)),
            "{step:?}, then Pause"
        );
        // And Play starts it.
        a.e.resume();
        a.settle().await;
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, then Play");

        // Pause and Play again, before it is there.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.e.pause();
        a.e.resume();
        drop(held);
        a.gate.open();
        a.settle().await;
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, then both");

        // The song that is there when the listener taps a row plays, and stays.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        let last = a.e.queue_snapshot().entries.last().unwrap().id;
        let e = a.e.clone();
        let tap = tokio::spawn(async move { e.play_entry(last, 0).await });
        tokio::time::sleep(Duration::from_millis(5)).await;
        drop(held);
        a.gate.open();
        tap.await.unwrap().unwrap();
        a.settle().await;
        assert_eq!(a.current(), last, "{step:?}, then a row");
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, row");

        // Next moves on once, from what was chosen.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        let e = a.e.clone();
        let next = tokio::spawn(async move { e.next().await });
        tokio::time::sleep(Duration::from_millis(5)).await;
        drop(held);
        a.gate.open();
        next.await.unwrap().unwrap();
        a.settle().await;
        let expected = match step {
            PlayTheSongThatWaits | RemoveTheSong | TapAQueueRow | Next | SkipAnUnplayableSong => {
                "c"
            }
            TapACollection => "n2",
            // Next came after the collection was tapped, so it wins.
            LookUpACollection | Previous | RetryAfterAnError => "b",
            NextIntoRadio | EndIntoRadio => "r1",
            EndIntoAFallback => "F1",
            StartAMoment => "s2",
            LookUpAMoment => "s1",
        };
        assert_eq!(a.now(), expected, "{step:?}, then Next");
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, Next");
    }
}

#[tokio::test]
async fn a_moment_that_ends_meanwhile_takes_its_late_steps_with_it() {
    let _alone = ALONE.lock().await;
    // Its first song is still being looked up.
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.gate.close(&["m1"]);
    let e = a.e.clone();
    tokio::spawn(async move { e.start_moment_from_songs(&ids(&["m1", "m2"])).await });
    a.blocked().await;
    a.e.stop_moment().unwrap();
    a.gate.open();
    a.settle().await;
    assert_eq!(a.now(), "m1", "the song that is on finishes");
    assert_eq!(a.heard(), Some((a.current(), true)));

    // It ended while more songs for it were fetched: the queue from before goes on.
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.gate.close(&["radio"]);
    a.e.start_moment_from_songs(&ids(&["m1"])).await.unwrap();
    let (e, entry) = (a.e.clone(), a.current());
    tokio::spawn(async move { e.on_player_event(PlayerEvent::Ended { entry }).await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    a.e.stop_moment().unwrap();
    a.gate.open();
    a.settle().await;
    assert_eq!(a.heard(), Some((a.current(), true)), "{}", a.now());
    assert!(["a", "b"].contains(&a.now().as_str()), "{}", a.now());

    // The same after Next, while its song still plays: that one isn't skipped.
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.gate.close(&["radio"]);
    a.e.start_moment_from_songs(&ids(&["m1"])).await.unwrap();
    let e = a.e.clone();
    tokio::spawn(async move { e.next().await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    a.e.stop_moment().unwrap();
    a.gate.open();
    a.settle().await;
    assert_eq!(a.now(), "m1");
    assert_eq!(a.heard(), Some((a.current(), true)));
}

#[tokio::test]
async fn songs_tapped_just_before_a_moment_waits_for_picks_are_picks() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a"]).await;
    a.gate.close(&["info p2"]);
    let e = a.e.clone();
    let tap = tokio::spawn(async move { e.play_tracks(&ids(&["p1", "p2"]), 0).await });
    a.blocked().await;
    a.e.start_moment_from_songs(&[]).await.unwrap();
    a.gate.open();
    tap.await.unwrap().unwrap();
    a.settle().await;
    assert_eq!(a.now(), "p1");
    let kind = a.e.moment().unwrap().kind;
    let music_engine::MomentKind::Songs(picks) = kind else {
        panic!("{kind:?}")
    };
    assert_eq!(picks.len(), 1, "only the song they tapped");
}

#[tokio::test]
async fn the_last_tap_wins_even_if_an_earlier_one_takes_longer() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.gate.close(&["info slow"]);
    let e = a.e.clone();
    let slow = tokio::spawn(async move { e.play_tracks(&ids(&["slow"]), 0).await });
    a.blocked().await;
    a.play(&["quick", "next"]).await;
    a.gate.open();
    slow.await.unwrap().unwrap();
    a.settle().await;
    assert_eq!(a.now(), "quick");
    assert_eq!(a.e.queue_snapshot().entries.len(), 2);

    // Paused while the tapped songs were looked up: they come up paused.
    a.gate.close(&["info slower"]);
    let e = a.e.clone();
    let slow = tokio::spawn(async move { e.play_tracks(&ids(&["slower"]), 0).await });
    a.blocked().await;
    a.e.pause();
    a.gate.open();
    slow.await.unwrap().unwrap();
    a.settle().await;
    assert_eq!(a.now(), "slower");
    assert_eq!(a.heard(), Some((a.current(), false)));
    // An old Pause doesn't hold back a new tap.
    a.play(&["new"]).await;
    a.settle().await;
    assert_eq!(a.heard(), Some((a.current(), true)));
}

#[tokio::test]
async fn late_reports_from_the_player_change_nothing() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b", "c"]).await;
    a.settle().await;
    let first = a.current();
    let b = a.entry("b");
    // It ends once, however often that is said.
    for _ in 0..2 {
        let ended = PlayerEvent::Ended { entry: first };
        a.e.on_player_event(ended).await.unwrap();
    }
    assert_eq!(a.now(), "b");

    // The player went on to `b` just as something else was chosen.
    a.e.play_entry(first, 0).await.unwrap();
    a.settle().await;
    a.gate.close(&["z"]);
    let e = a.e.clone();
    let tap = tokio::spawn(async move { e.play_tracks(&ids(&["z", "y"]), 0).await });
    a.blocked().await;
    for ev in [
        PlayerEvent::AdvancedTo { entry: b },
        PlayerEvent::State {
            entry: None,
            state: PlaybackState::Playing,
        },
        PlayerEvent::Ended { entry: b },
    ] {
        a.e.on_player_event(ev).await.unwrap();
    }
    assert_eq!(a.now(), "z");
    assert_eq!(a.e.playback_state(), PlaybackState::Loading);
    a.gate.open();
    tap.await.unwrap().unwrap();
    // Or said even later, when the new song is there.
    a.e.on_player_event(PlayerEvent::AdvancedTo { entry: b })
        .await
        .unwrap();
    a.settle().await;
    assert_eq!(a.now(), "z");
    assert_eq!(a.heard(), Some((a.current(), true)));

    // The same within one queue: back to `a` just as the player went on to `b`.
    a.play(&["a", "b", "c"]).await;
    a.settle().await;
    let (first, c) = (a.current(), a.entry("c"));
    a.e.play_entry(c, 0).await.unwrap();
    a.e.on_player_event(PlayerEvent::AdvancedTo {
        entry: a.entry("b"),
    })
    .await
    .unwrap();
    assert_eq!(a.now(), "c");
    a.e.on_player_event(PlayerEvent::Ended { entry: first })
        .await
        .unwrap();
    assert_eq!(a.now(), "c");
}

#[tokio::test]
async fn a_song_removed_as_the_player_reaches_it_is_left_for_the_next() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b", "c"]).await;
    a.settle().await;
    let b = a.entry("b");
    a.e.edit_queue(|q| q.remove(None, b)).unwrap();
    a.e.on_player_event(PlayerEvent::AdvancedTo { entry: b })
        .await
        .unwrap();
    a.settle().await;
    assert_eq!(a.now(), "c");
    assert_eq!(a.heard(), Some((a.current(), true)));
}

/// Everything at once, from several threads. Whatever the order was, it doesn't hang, and
/// the player ends up with the song the queue is on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_player_and_the_queue_agree_after_any_order() {
    let _alone = ALONE.lock().await;
    for round in 0..15_u64 {
        let (_dir, mut a) = app();
        a.play(&["a", "b", "c", "d"]).await;
        a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
            .unwrap();
        let ended = Arc::new(Mutex::new(HashSet::new()));
        let jobs = (0..4_u64).map(|n| {
            let e = a.e.clone();
            let ended = ended.clone();
            tokio::spawn(async move {
                let mut seed = round * 4 + n + 1;
                for _ in 0..12 {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let entry = e.queue_snapshot().current;
                    let _ = match (seed >> 33) % 9 {
                        0 => e.play_tracks(&ids(&["x", "y", "gone", "z"]), 0).await,
                        1 => e.next().await,
                        2 => e.previous().await,
                        3 => e.start_moment_from_songs(&ids(&["m", "n"])).await,
                        4 => e.stop_moment(),
                        5 => {
                            e.pause();
                            Ok(())
                        }
                        6 => {
                            e.resume();
                            Ok(())
                        }
                        7 => match entry {
                            Some(entry) => {
                                ended.lock().unwrap().insert(entry);
                                e.on_player_event(PlayerEvent::Ended { entry }).await
                            }
                            None => Ok(()),
                        },
                        _ => match entry {
                            Some(entry) => e.edit_queue(|q| q.remove(None, entry)),
                            None => Ok(()),
                        },
                    };
                }
            })
        });
        let all = async {
            for j in jobs.collect::<Vec<_>>() {
                j.await.unwrap();
            }
        };
        tokio::time::timeout(Duration::from_secs(20), all)
            .await
            .expect("it hangs");
        let agree = |a: &App| match a.heard() {
            None => true,
            // The current song can't be played, and the one before it is silent: paused, or
            // over by itself, which needs no Pause.
            Some((entry, playing)) if a.e.playback_state() == PlaybackState::Error => {
                !playing || ended.lock().unwrap().contains(&entry)
            }
            Some((entry, _)) => Some(entry) == a.e.queue_snapshot().current,
        };
        for _ in 0..50 {
            a.settle().await;
            if agree(&a) {
                break;
            }
        }
        let current = a.e.queue_snapshot().current;
        assert!(agree(&a), "round {round}: {:?}, {current:?}", a.heard());
    }
}

#[tokio::test]
async fn play_starts_a_song_again_whose_lookup_was_dropped() {
    let (_dir, mut a) = app();
    a.gate.close(&["b"]);
    a.play(&["a", "b", "c"]).await;
    let b = a.entry("b");
    let e = a.e.clone();
    let job = tokio::spawn(async move { e.play_entry(b, 0).await });
    a.blocked().await;
    job.abort();
    let _ = job.await;
    assert_eq!(a.current(), b);
    assert_eq!(a.e.playback_state(), PlaybackState::Paused);
    a.gate.open();
    a.settle().await;
    a.sent.clear();
    a.e.resume();
    a.settle().await;
    let loads = |c: &PlayerCommand| matches!(c, PlayerCommand::Load { entry, autoplay: true, .. } if *entry == b);
    assert!(a.sent.iter().any(loads), "{:?}", a.sent);
}

#[tokio::test]
async fn a_dropped_lookup_leaves_a_newer_choice_alone() {
    let (_dir, mut a) = app();
    a.gate.close(&["b"]);
    a.play(&["a", "b", "c"]).await;
    let (b, c) = (a.entry("b"), a.entry("c"));
    let e = a.e.clone();
    let job = tokio::spawn(async move { e.play_entry(b, 0).await });
    a.blocked().await;
    a.e.play_entry(c, 0).await.unwrap();
    let state = a.e.playback_state();
    job.abort();
    let _ = job.await;
    a.settle().await;
    assert_eq!(a.current(), c);
    assert_eq!(a.e.playback_state(), state);
}

#[tokio::test]
async fn play_starts_the_last_song_again_when_the_radio_after_it_was_dropped() {
    let (_dir, mut a) = app();
    a.gate.close(&["radio"]);
    a.play(&["a"]).await;
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    let entry = a.current();
    a.e.on_player_event(PlayerEvent::Position {
        entry,
        position_ms: 200_000,
        sampled_at_unix_ms: 1,
    })
    .await
    .unwrap();
    let e = a.e.clone();
    let job = tokio::spawn(async move { e.on_player_event(PlayerEvent::Ended { entry }).await });
    a.blocked().await;
    a.settle().await;
    a.sent.clear();
    job.abort();
    let _ = job.await;
    a.e.resume();
    a.settle().await;
    let again = |c: &PlayerCommand| matches!(c, PlayerCommand::Load { entry: e, start_ms: 0, .. } if *e == entry);
    assert!(a.sent.iter().any(again), "{:?}", a.sent);
}

#[tokio::test]
async fn a_slow_moment_cannot_replace_a_newer_song_choice() {
    let _alone = ALONE.lock().await;
    let (_dir, mut app) = app();
    app.play(&["a", "b"]).await;
    let b = app.entry("b");
    app.gate.close(&["info moment"]);
    let engine = app.e.clone();
    let job = tokio::spawn(async move { engine.start_moment_from_songs(&ids(&["moment"])).await });
    app.blocked().await;
    app.e.play_entry(b, 0).await.unwrap();
    assert_eq!(app.current(), b);

    app.gate.open();
    let _ = job.await.unwrap();
    app.settle().await;
    assert_eq!(app.current(), b);
    assert!(app.e.moment().is_none());
}

/// The same, and a moment ends while the radio is fetched.
#[tokio::test]
async fn a_moment_ends_while_next_from_a_broken_song_fetches() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.gate.close(&["radio"]);
    a.e.start_moment_from_songs(&ids(&["m1"])).await.unwrap();
    a.settle().await;
    let entry = a.current();
    a.gate.close(&["radio", "m1"]);
    let e = a.e.clone();
    let job = tokio::spawn(async move {
        let _ = e.on_player_event(broken(entry)).await;
    });
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(a.e.playback_state(), PlaybackState::Buffering);
    let e = a.e.clone();
    tokio::spawn(async move { e.next().await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.e.stop_moment().unwrap();
    a.gate.open();
    let _ = job.await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    a.settle().await;
    let s = a.e.playback_state();
    assert!(
        !matches!(s, PlaybackState::Loading | PlaybackState::Buffering)
            || a.sent
                .iter()
                .filter(|c| matches!(c, PlayerCommand::Load { .. }))
                .count()
                > 2,
        "stuck in {s:?}"
    );
}

/// A collection tapped after a moment was asked for, but found after it.
#[tokio::test]
async fn a_later_collection_wins_whichever_is_found_first() {
    let _alone = ALONE.lock().await;
    let mut got = vec![];
    for moment_first in [false, true] {
        let (_dir, mut a) = app();
        a.play(&["a", "b"]).await;
        a.gate.close(&["info s1", "info z1"]);
        let e = a.e.clone();
        let m = tokio::spawn(async move { e.start_moment_from_songs(&ids(&["s1", "s2"])).await });
        a.blocked().await;
        let e = a.e.clone();
        let c = tokio::spawn(async move { e.play_tracks(&ids(&["z1", "z2"]), 0).await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        if moment_first {
            a.gate.close(&["info z1"]);
            let _ = m.await.unwrap();
            a.gate.open();
            c.await.unwrap().unwrap();
        } else {
            a.gate.close(&["info s1"]);
            c.await.unwrap().unwrap();
            a.gate.open();
            let _ = m.await.unwrap();
        }
        a.settle().await;
        got.push((a.now(), a.e.moment().is_some()));
    }
    assert_eq!(
        got[0], got[1],
        "(song, moment on) depends on which lookup was quicker"
    );
}

fn broken(entry: QueueEntryId) -> PlayerEvent {
    PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Network,
        message: "cut".into(),
    }
}
