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
use music_engine::{EndBehaviour, Engine, PlayerCommands, QueuePoint, Registry};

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
    /// What [`begin`] left running.
    jobs: Mutex<Vec<tokio::task::JoinHandle<Result<()>>>>,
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
        jobs: Mutex::default(),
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

    async fn ends(&self) {
        let entry = self.current();
        self.e
            .on_player_event(PlayerEvent::Ended { entry })
            .await
            .unwrap();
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

    /// Settles, and on a slow computer goes on until `there`. For what is still to come; that
    /// nothing else comes can only be given some time, which [`App::settle`] does.
    async fn settle_until(&mut self, there: impl Fn(&Self) -> bool) {
        for _ in 0..100 {
            self.settle().await;
            if there(self) {
                return;
            }
        }
    }

    /// Whether the player has the song after the one it was last told to load.
    fn has_preloaded(&self) -> bool {
        let last = self.sent.iter().rev().find(|c| {
            matches!(
                c,
                PlayerCommand::Load { .. } | PlayerCommand::Preload { .. }
            )
        });
        matches!(last, Some(PlayerCommand::Preload { .. }))
    }

    /// Whether the player has the current song, with sound or without.
    fn plays(&self, sound: bool) -> bool {
        self.heard() == Some((self.current(), sound))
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
    PlayAfterAStop,
    RemoveTheSong,
    TapAQueueRow,
    TapACollection,
    LookUpACollection,
    Next,
    Previous,
    NextIntoRadio,
    EndIntoALinkedPlaylist,
    EndIntoRadio,
    EndIntoAFallback,
    SkipAnUnplayableSong,
    RetryAfterAnError,
    StartAMoment,
    LookUpAMoment,
}
use Earlier::*;

const EARLIER: [Earlier; 16] = [
    PlayTheSongThatWaits,
    PlayAfterAStop,
    RemoveTheSong,
    TapAQueueRow,
    TapACollection,
    LookUpACollection,
    Next,
    Previous,
    NextIntoRadio,
    EndIntoALinkedPlaylist,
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
        a.jobs.lock().unwrap().push(tokio::spawn(f));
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
        PlayAfterAStop => {
            a.play(&["a"]).await;
            a.gate.close(&["list"]);
            a.e.link_playlist(&pid("L")).await.unwrap();
            let stop = QueuePoint::StopAfter(a.current());
            a.e.edit_queue(|q| q.set_point(None, Some(stop))).unwrap();
            a.ends().await;
            assert_eq!(a.e.playback_state(), PlaybackState::Idle);
            // The playlist is there when Play is pressed.
            a.gate.open();
            until("the playlist is there", || {
                a.e.queue_snapshot().linked.is_empty()
            })
            .await;
            let held = hold_workers();
            a.e.resume();
            return Some(held);
        }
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
        EndIntoALinkedPlaylist => {
            a.gate.close(&["list"]);
            a.play(&["a"]).await;
            a.e.link_playlist(&pid("L")).await.unwrap();
            ended(a);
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
        a.settle_until(|a| a.now() == "z1" && a.plays(true)).await;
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
        a.settle_until(|a| a.now() == "m1" && a.plays(true)).await;
        assert_eq!(a.now(), "m1", "{step:?}, then a moment");
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, moment");

        // Pause. What was chosen still comes, without a sound.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.e.pause();
        drop(held);
        a.gate.open();
        a.settle_until(|a| a.plays(false)).await;
        assert_eq!(
            a.heard(),
            Some((a.current(), false)),
            "{step:?}, then Pause"
        );
        // And Play starts it.
        a.e.resume();
        a.settle_until(|a| a.plays(true)).await;
        assert_eq!(a.heard(), Some((a.current(), true)), "{step:?}, then Play");

        // Pause and Play again, before it is there.
        let (_dir, mut a) = app();
        let held = begin(&a, step).await;
        a.e.pause();
        a.e.resume();
        drop(held);
        a.gate.open();
        a.settle_until(|a| a.plays(true)).await;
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
        a.settle_until(|a| a.current() == last && a.plays(true))
            .await;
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
        let expected = match step {
            EndIntoALinkedPlaylist => "L1",
            PlayAfterAStop => "L2",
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
        a.settle_until(|a| a.now() == expected && a.plays(true))
            .await;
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
    a.settle_until(|a| a.now() == "m1" && a.plays(true)).await;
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
    a.settle_until(|a| a.now() != "m1" && a.plays(true)).await;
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
    a.settle_until(|a| a.now() == "m1" && a.plays(true)).await;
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
    a.settle_until(|a| a.now() == "p1").await;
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
    a.settle_until(|a| a.now() == "quick").await;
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
    a.settle_until(|a| a.now() == "slower" && a.plays(false))
        .await;
    assert_eq!(a.now(), "slower");
    assert_eq!(a.heard(), Some((a.current(), false)));
    // An old Pause doesn't hold back a new tap.
    a.play(&["new"]).await;
    a.settle_until(|a| a.plays(true)).await;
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
    a.settle_until(|a| a.now() == "z" && a.plays(true)).await;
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
    a.settle_until(|a| a.now() == "c" && a.plays(true)).await;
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
    let _alone = ALONE.lock().await;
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
    let loads = |c: &PlayerCommand| matches!(c, PlayerCommand::Load { entry, autoplay: true, .. } if *entry == b);
    a.settle_until(|a| a.sent.iter().any(loads)).await;
    assert!(a.sent.iter().any(loads), "{:?}", a.sent);
}

#[tokio::test]
async fn a_dropped_lookup_leaves_a_newer_choice_alone() {
    let _alone = ALONE.lock().await;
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
async fn a_dropped_look_for_what_comes_next_does_not_repeat_the_song() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.gate.close(&["list"]);
    a.play(&["a"]).await;
    a.e.link_playlist(&pid("L")).await.unwrap();
    let (e, entry) = (a.e.clone(), a.current());
    let job = tokio::spawn(async move { e.on_player_event(PlayerEvent::Ended { entry }).await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    job.abort();
    let _ = job.await;
    assert_eq!(a.e.playback_state(), PlaybackState::Paused);
    a.gate.open();
    a.e.resume();
    a.settle_until(|a| a.now() == "L1" && a.plays(true)).await;
    assert_eq!(a.now(), "L1");
    assert_eq!(a.heard(), Some((a.current(), true)));
}

/// Whatever is dropped halfway, playback doesn't wait for it, and Play still plays.
#[tokio::test]
async fn work_dropped_at_any_point_leaves_nothing_waiting() {
    let _alone = ALONE.lock().await;
    let waits = [PlaybackState::Loading, PlaybackState::Buffering];
    for step in EARLIER {
        // The first wait, and the one after it: the song that a refill or a lookup found.
        for later in ["", "r1", "L1", "F1", "gone2", "s1"] {
            let (_dir, mut a) = app();
            // Those run on the engine's own workers, so nobody can drop them.
            if begin(&a, step).await.is_some() {
                break;
            }
            if !later.is_empty() {
                a.gate.open();
                a.gate.close(&[later]);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let jobs = std::mem::take(&mut *a.jobs.lock().unwrap());
            for job in jobs {
                job.abort();
                let _ = job.await;
            }
            let about = format!("{step:?}, dropped at {later:?}");
            a.gate.open();
            a.settle().await;
            // Unless the player has the song, and hasn't said anything about it yet.
            let has = a.heard() == Some((a.current(), true));
            assert!(has || !waits.contains(&a.e.playback_state()), "{about}");
            a.e.resume();
            // A busy computer can take longer than one `settle` to load it.
            for _ in 0..100 {
                a.settle().await;
                if a.heard() == Some((a.current(), true))
                    || a.e.playback_state() == PlaybackState::Error
                {
                    break;
                }
            }
            if a.now().starts_with("gone") {
                assert_eq!(a.e.playback_state(), PlaybackState::Error, "{about}");
            } else {
                assert_eq!(a.heard(), Some((a.current(), true)), "{about}, then Play");
            }
        }
    }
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
        "stuck in {s:?} {} {:?} {:?}",
        a.now(),
        a.heard(),
        a.sent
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

async fn hold_retry(a: &mut App) -> tokio::task::JoinHandle<()> {
    a.play(&["a", "b"]).await;
    let entry = a.current();
    a.e.on_player_event(PlayerEvent::Position {
        entry,
        position_ms: 12000,
        sampled_at_unix_ms: 1000,
    })
    .await
    .unwrap();
    a.settle().await;
    a.sent.clear();
    a.gate.close(&["a"]);
    let e = a.e.clone();
    let job = tokio::spawn(async move {
        e.on_player_event(PlayerEvent::Error {
            entry: Some(entry),
            kind: PlayerErrorKind::Network,
            message: "temporary".into(),
        })
        .await
        .unwrap();
    });
    a.blocked().await;
    job
}

#[tokio::test]
async fn aborted_recovery_does_not_stay_buffering() {
    let _alone = ALONE.lock().await;
    let (_dir, mut app) = app();
    let job = hold_retry(&mut app).await;
    let entry = app.current();
    job.abort();
    assert!(job.await.unwrap_err().is_cancelled());
    app.gate.open();
    app.settle().await;
    assert_eq!(app.current(), entry);
    assert_eq!(app.e.playback_state(), PlaybackState::Paused);
}

#[tokio::test]
async fn end_while_retry_waits_is_not_lost_when_retry_is_cancelled_by_progress() {
    let _alone = ALONE.lock().await;
    let (_dir, mut app) = app();
    app.play(&["a", "b"]).await;
    app.settle().await;
    let load = app.load();
    let entry = app.current();
    app.report(
        load,
        1,
        PlayerEvent::Position {
            entry,
            position_ms: 12_000,
            sampled_at_unix_ms: 1_000,
        },
    )
    .await;
    app.gate.close(&["a"]);
    let engine = app.e.clone();
    let job = tokio::spawn(async move {
        engine
            .on_player_report(PlayerReport {
                load,
                seq: 2,
                event: PlayerEvent::Error {
                    entry: Some(entry),
                    kind: PlayerErrorKind::Network,
                    message: "temporary".into(),
                },
            })
            .await
            .unwrap();
    });
    app.blocked().await;
    app.report(load, 5, PlayerEvent::Ended { entry }).await;
    for (seq, position_ms) in [(3, 58_000), (4, 59_000)] {
        app.report(
            load,
            seq,
            PlayerEvent::Position {
                entry,
                position_ms,
                sampled_at_unix_ms: (seq as u64) * 1000,
            },
        )
        .await;
    }
    app.gate.open();
    job.await.unwrap();
    app.settle().await;
    assert_eq!(app.current(), app.entry("b"));
}

/// An error that doesn't stop the music is only watched. That can be dropped too.
#[tokio::test]
async fn an_error_after_a_dropped_watch_is_still_handled() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.settle().await;
    let (entry, load) = (a.current(), a.load());
    let playing = PlayerEvent::State {
        entry: Some(entry),
        state: PlaybackState::Playing,
    };
    a.report(load, 1, playing).await;
    a.report(load, 2, at(entry, 1_000)).await;
    a.report(load, 3, at(entry, 2_000)).await;
    let e = a.e.clone();
    let event = broken(entry);
    let watch = tokio::spawn(async move {
        let seq = 4;
        e.on_player_report(PlayerReport { load, seq, event }).await
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    watch.abort();
    let _ = watch.await;
    assert_eq!(a.e.playback_state(), PlaybackState::Playing);
    // The music has stopped by now.
    tokio::time::sleep(Duration::from_millis(1_600)).await;
    a.sent.clear();
    a.report(load, 5, broken(entry)).await;
    a.settle_until(|a| !a.starts().is_empty()).await;
    assert_eq!(a.starts(), [2_000]);
}

/// The song ends while it is loaded again. Where the player was tells which end it was.
#[tokio::test]
async fn an_end_during_a_retry_counts_only_at_the_end_of_the_song() {
    let _alone = ALONE.lock().await;
    for (place, late, next) in [
        // The buffer lasted to the end.
        (239_000, None, true),
        (100_000, Some(239_000), true),
        // The broken stream gave up.
        (100_000, None, false),
        (235_000, None, false),
        (100_000, Some(101_000), false),
    ] {
        let (_dir, mut a) = app();
        a.play(&["a", "b"]).await;
        a.settle().await;
        let (entry, load) = (a.current(), a.load());
        let length = PlayerEvent::Duration {
            entry,
            duration_ms: 240_000,
        };
        a.report(load, 1, length).await;
        a.report(load, 2, at(entry, place)).await;
        a.gate.close(&["a"]);
        let e = a.e.clone();
        let event = broken(entry);
        tokio::spawn(async move {
            let seq = 3;
            e.on_player_report(PlayerReport { load, seq, event }).await
        });
        a.blocked().await;
        a.sent.clear();
        let e = a.e.clone();
        let reports = tokio::spawn(async move {
            let event = PlayerEvent::Ended { entry };
            let r = PlayerReport {
                load,
                seq: 5,
                event,
            };
            e.on_player_report(r).await.unwrap();
            if let Some(place) = late {
                let event = at(entry, place);
                let r = PlayerReport {
                    load,
                    seq: 4,
                    event,
                };
                e.on_player_report(r).await.unwrap();
            }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        a.gate.open();
        reports.await.unwrap();
        tokio::time::sleep(Duration::from_millis(2_300)).await;
        let song = if next { "b" } else { "a" };
        a.settle_until(|a| a.now() == song && a.plays(true)).await;
        let about = format!("at {place}, then {late:?}");
        assert_eq!(a.now(), song, "{about}");
        assert_eq!(a.heard(), Some((a.current(), true)), "{about}");
        let from = if next { 0 } else { late.unwrap_or(place) };
        assert_eq!(a.starts(), [from], "{about}");
    }
}

/// What a late or repeated report can say about an earlier Load.
#[tokio::test]
async fn reports_about_an_earlier_load_change_nothing() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b", "c"]).await;
    let (first, b, c) = (a.current(), a.entry("b"), a.entry("c"));
    a.settle_until(App::has_preloaded).await;
    let old = a.load();
    // The same song from the start: only the number tells the two apart.
    a.e.play_entry(first, 0).await.unwrap();
    a.settle_until(App::has_preloaded).await;
    let now = a.load();
    assert!(now > old && old > 0);
    a.report(now, 10, at(first, 3_000)).await;
    for (seq, event) in [
        PlayerEvent::Ended { entry: first },
        PlayerEvent::AdvancedTo { entry: b },
        at(first, 200_000),
        PlayerEvent::Duration {
            entry: first,
            duration_ms: 1,
        },
        PlayerEvent::State {
            entry: Some(first),
            state: PlaybackState::Paused,
        },
        broken(first),
    ]
    .into_iter()
    .enumerate()
    {
        a.sent.clear();
        a.report(old, 20 + seq as u32, event.clone()).await;
        a.settle().await;
        assert_eq!(a.current(), first, "{event:?}");
        assert_ne!(a.e.playback_state(), PlaybackState::Paused, "{event:?}");
        assert!(a.sent.is_empty(), "{event:?}: {:?}", a.sent);
    }
    // And the real end moves on.
    a.report(now, 30, PlayerEvent::Ended { entry: first }).await;
    assert_eq!(a.current(), b);
    a.settle().await;

    // The player went on to `b` once; that is said again after `c` was chosen.
    a.e.play_entry(c, 0).await.unwrap();
    a.settle().await;
    a.report(now, 31, PlayerEvent::AdvancedTo { entry: b })
        .await;
    assert_eq!(a.current(), c);
}

#[tokio::test]
async fn an_older_position_or_state_does_not_replace_a_newer_one() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.settle().await;
    let (entry, load) = (a.current(), a.load());
    let state = |state| PlayerEvent::State {
        entry: Some(entry),
        state,
    };
    a.report(load, 2, state(PlaybackState::Playing)).await;
    a.report(load, 1, state(PlaybackState::Buffering)).await;
    assert_eq!(a.e.playback_state(), PlaybackState::Playing);
    a.report(load, 5, at(entry, 58_000)).await;
    a.report(load, 4, at(entry, 12_000)).await;
    // A state is not older because a position overtook it.
    a.report(load, 3, state(PlaybackState::Paused)).await;
    assert_eq!(a.e.playback_state(), PlaybackState::Paused);
    a.report(load, 6, state(PlaybackState::Playing)).await;
    a.sent.clear();
    a.report(load, 7, broken(entry)).await;
    a.settle_until(|a| !a.starts().is_empty()).await;
    assert_eq!(a.starts(), [58_000]);

    // The new load counts from its own start again.
    let next = a.load();
    a.sent.clear();
    a.report(load, 8, at(entry, 90_000)).await;
    a.report(next, 9, at(entry, 58_500)).await;
    a.report(next, 10, broken(entry)).await;
    tokio::time::sleep(Duration::from_millis(2_300)).await;
    a.settle().await;
    assert_eq!(a.starts(), [58_500]);
}

/// The player says twice that it went on to the preloaded song.
#[tokio::test]
async fn going_on_twice_to_the_same_song_does_not_start_its_count_again() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b", "c"]).await;
    a.settle().await;
    let (b, load) = (a.entry("b"), a.load());
    a.report(load, 1, PlayerEvent::AdvancedTo { entry: b })
        .await;
    a.report(load, 2, at(b, 40_000)).await;
    a.report(load, 3, PlayerEvent::AdvancedTo { entry: b })
        .await;
    a.sent.clear();
    a.report(load, 4, broken(b)).await;
    a.settle().await;
    assert_eq!(a.starts(), [40_000]);
}

fn at(entry: QueueEntryId, position_ms: u64) -> PlayerEvent {
    PlayerEvent::Position {
        entry,
        position_ms,
        sampled_at_unix_ms: position_ms,
    }
}

fn broken(entry: QueueEntryId) -> PlayerEvent {
    PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Network,
        message: "cut".into(),
    }
}

impl App {
    /// The number of the last Load.
    fn load(&self) -> u32 {
        let number = |c: &PlayerCommand| match c {
            PlayerCommand::Load { load, .. } => Some(*load),
            _ => None,
        };
        self.sent.iter().rev().find_map(number).unwrap()
    }

    fn starts(&self) -> Vec<u64> {
        let start = |c: &PlayerCommand| match c {
            PlayerCommand::Load { start_ms, .. } => Some(*start_ms),
            _ => None,
        };
        self.sent.iter().filter_map(start).collect()
    }

    async fn report(&self, load: u32, seq: u32, event: PlayerEvent) {
        self.e
            .on_player_report(PlayerReport { load, seq, event })
            .await
            .unwrap();
    }
}

/// Next, while the song is being loaded again, has to fetch radio, and that is dropped.
#[tokio::test]
async fn next_into_radio_from_a_broken_song_dropped() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    let job = hold_retry_one(&mut a).await;
    let e = a.e.clone();
    a.gate.close(&["a", "radio"]);
    let next = tokio::spawn(async move { e.next().await });
    a.blocked().await;
    tokio::time::sleep(Duration::from_millis(30)).await;
    next.abort();
    let _ = next.await;
    a.gate.open();
    let _ = job.await;
    let waits = [PlaybackState::Loading, PlaybackState::Buffering];
    // Unless the player has a song, and hasn't said anything about it yet.
    let stuck = |a: &App| waits.contains(&a.e.playback_state()) && !a.plays(true);
    a.settle_until(|a| !stuck(a)).await;
    assert!(!stuck(&a), "stuck in {:?}", a.e.playback_state());
}

async fn hold_retry_one(a: &mut App) -> tokio::task::JoinHandle<()> {
    a.play(&["a"]).await;
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.gate.open();
    a.settle_until(|a| a.e.queue_snapshot().entries.len() > 1)
        .await;
    // Empty the queue after `a` again, so that Next has to fetch.
    let entries = a.e.queue_snapshot();
    let cur = entries.current.unwrap();
    for e in entries.entries.iter().filter(|e| e.id != cur) {
        let id = e.id;
        a.gate.close(&["radio"]);
        let _ = a.e.edit_queue(|q| q.remove(None, id));
    }
    a.gate.close(&["a", "radio"]);
    let e = a.e.clone();
    let job = tokio::spawn(async move {
        let _ = e.on_player_event(broken(cur)).await;
    });
    a.blocked().await;
    job
}

/// The network drops 9 s before the end. The player says error, then "completed".
#[tokio::test]
async fn a_stream_that_breaks_near_the_end_is_not_the_end() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.settle().await;
    let (entry, load) = (a.current(), a.load());
    a.report(
        load,
        1,
        PlayerEvent::Duration {
            entry,
            duration_ms: 240_000,
        },
    )
    .await;
    a.report(load, 2, at(entry, 231_000)).await;
    a.sent.clear();
    let e = a.e.clone();
    let job = tokio::spawn(async move {
        e.on_player_report(PlayerReport {
            load,
            seq: 3,
            event: broken(entry),
        })
        .await
        .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.report(load, 4, PlayerEvent::Ended { entry }).await;
    job.await.unwrap();
    a.settle().await;
    assert_eq!(
        (a.now().as_str(), a.starts()),
        ("a", vec![231_000]),
        "the last 9 s are lost"
    );
}

/// Seek back during a retry; then what the player had said before arrives.
#[tokio::test]
async fn a_seek_during_a_retry_survives_late_reports() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.settle().await;
    let (entry, load) = (a.current(), a.load());
    a.report(
        load,
        1,
        PlayerEvent::Duration {
            entry,
            duration_ms: 240_000,
        },
    )
    .await;
    a.report(load, 2, at(entry, 230_000)).await;
    a.gate.close(&["a"]);
    a.sent.clear();
    let e = a.e.clone();
    tokio::spawn(async move {
        e.on_player_report(PlayerReport {
            load,
            seq: 3,
            event: broken(entry),
        })
        .await
    });
    a.blocked().await;
    a.e.seek(30_000);
    a.report(load, 4, at(entry, 238_000)).await;
    a.report(load, 5, PlayerEvent::Ended { entry }).await;
    a.gate.open();
    tokio::time::sleep(Duration::from_millis(400)).await;
    a.settle().await;
    assert_eq!(
        (a.now().as_str(), a.starts()),
        ("a", vec![30_000]),
        "the listener went back to 0:30"
    );
}

/// Next on a breaking song has to fetch radio first. Pause and Play meanwhile don't call
/// that off.
#[tokio::test]
async fn next_goes_on_after_pause_and_play_while_it_is_fetching() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.gate.close(&["radio"]);
    a.play(&["a"]).await;
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.settle().await;
    let entry = a.current();
    a.gate.close(&["a", "radio"]);
    let e = a.e.clone();
    let broke = PlayerEvent::Error {
        entry: Some(entry),
        kind: PlayerErrorKind::Network,
        message: "cut".into(),
    };
    tokio::spawn(async move { e.on_player_event(broke).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let e = a.e.clone();
    tokio::spawn(async move { e.next().await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.e.pause();
    a.e.resume();
    a.gate.open();
    tokio::time::sleep(Duration::from_millis(500)).await;
    a.settle().await;
    assert_eq!(
        a.now(),
        "r1",
        "Next was forgotten: {:?}",
        a.e.playback_state()
    );
}

/// Everything at once: a moment with a stop point, whose songs break, come back and end. Then the listener's own queue goes on where it was.
#[tokio::test]
async fn a_moment_with_a_stop_and_broken_songs_ends_in_order() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    let own = a.current();
    a.e.start_moment_from_songs(&ids(&["m1", "m2", "m3"]))
        .await
        .unwrap();
    let stop = QueuePoint::StopAfter(a.entry("m2"));
    a.e.edit_queue(|q| q.set_point(None, Some(stop))).unwrap();
    a.settle().await;

    // The first song breaks, is loaded again from the same place, and ends.
    let (m1, load) = (a.current(), a.load());
    a.report(load, 1, at(m1, 50_000)).await;
    a.sent.clear();
    a.report(load, 2, broken(m1)).await;
    a.settle().await;
    assert_eq!(a.starts(), [50_000]);
    let load = a.load();
    a.report(load, 3, PlayerEvent::Ended { entry: m1 }).await;
    a.settle().await;
    let number = a.load();
    // Reports from before start nothing.
    a.sent.clear();
    a.report(load, 4, broken(m1)).await;
    a.report(load, 5, PlayerEvent::Ended { entry: m1 }).await;
    a.settle().await;
    assert_eq!((a.now().as_str(), a.starts()), ("m2", vec![]));

    // The song at the stop point breaks too, and the music stops after it.
    let (m2, load) = (a.current(), number);
    a.report(load, 6, at(m2, 9_000)).await;
    a.sent.clear();
    a.report(load, 7, broken(m2)).await;
    a.settle().await;
    assert_eq!(a.starts(), [9_000]);
    let load = a.load();
    a.sent.clear();
    a.report(load, 8, PlayerEvent::Ended { entry: m2 }).await;
    a.settle().await;
    assert!(a.starts().is_empty(), "stopped at the point: {:?}", a.sent);

    // Turned off: the listener's own queue is back, and plays.
    a.e.stop_moment().unwrap();
    a.settle().await;
    let q = a.e.queue_snapshot();
    assert!(
        q.entries
            .iter()
            .any(|e| e.id == own || e.track.title == "a")
    );
    assert!(q.entries.iter().any(|e| e.track.title == "b"));
    a.e.resume();
    a.settle_until(|a| a.plays(true)).await;
    assert_eq!(a.heard(), Some((a.current(), true)), "{}", a.now());
}

/// Starting a song over drops what was preloaded after it. Preloaded again, it counts.
#[tokio::test]
async fn the_song_after_one_that_was_started_over_is_noticed() {
    let _alone = ALONE.lock().await;
    let (_dir, mut a) = app();
    a.play(&["a", "b"]).await;
    a.settle().await;
    let (first, b) = (a.current(), a.entry("b"));
    a.e.play_entry(first, 0).await.unwrap();
    a.settle().await;
    a.report(a.load(), 1, PlayerEvent::AdvancedTo { entry: b })
        .await;
    assert_eq!(a.now(), "b");
}

/// The session can be saved at any moment, also between a song's end and the next load.
#[tokio::test]
async fn closed_while_the_next_playlist_loads_play_goes_on_with_it() {
    let _alone = ALONE.lock().await;
    let (dir, a) = app();
    a.gate.close(&["list"]);
    a.play(&["a"]).await;
    a.e.link_playlist(&pid("L")).await.unwrap();
    let (e, entry) = (a.e.clone(), a.current());
    let job = tokio::spawn(async move { e.on_player_event(PlayerEvent::Ended { entry }).await });
    a.blocked().await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    a.e.edit_queue(|q| q.pin(None, entry, true)).unwrap(); // Saves the session.

    // Read as it is on disk now, before this app gets any further.
    let copy = tempfile::tempdir().unwrap();
    copy_all(dir.path(), copy.path());
    job.abort();
    let mut b = open(copy.path());
    assert_eq!(b.now(), "a");
    b.e.resume();
    b.settle_until(|b| b.now() == "L1" && b.plays(true)).await;
    assert_eq!(b.now(), "L1");
    assert_eq!(b.heard(), Some((b.current(), true)));
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..5_000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("not in time: {what}");
}

fn copy_all(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap() {
        let f = f.unwrap();
        if f.file_type().unwrap().is_dir() {
            copy_all(&f.path(), &to.join(f.file_name()));
        } else {
            std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
        }
    }
}
