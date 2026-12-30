//! What a song's menu in the queue does: add after it, stop or loop there, link playlists,
//! dislike and ban. Also the listener's playlists.
#![allow(clippy::unwrap_used)]
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{
    Advance, EndBehaviour, Engine, EntryOrigin, PlayerCommands, Queue, QueuePoint, Registry,
    RepeatMode, ShuffleMode, Trigger,
};

// ---- the planner alone ------------------------------------------------------------------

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

fn tracks(names: &[&str]) -> Vec<Track> {
    names.iter().map(|n| track(n)).collect()
}

fn list(n: &str) -> Playlist {
    Playlist {
        id: format!("fake:{n}").parse().unwrap(),
        title: format!("List {n}"),
        owner: None,
        description: None,
        track_count: None,
        artwork: vec![],
        revision: None,
    }
}

fn queue_of(names: &[&str]) -> (Queue, Vec<QueueEntryId>) {
    let mut q = Queue::default();
    let ids = q.append(tracks(names));
    (q, ids)
}

fn titles(q: &Queue) -> Vec<String> {
    let q = q.snapshot();
    q.entries.into_iter().map(|e| e.track.title).collect()
}

fn now(q: &Queue) -> String {
    q.current().unwrap().track.title.clone()
}

fn radio(names: &[&str]) -> Vec<(Track, music_engine::Reason)> {
    let reason = music_engine::Reason {
        code: "radio".into(),
        text: String::new(),
        source: "fake".into(),
        algorithm_version: 1,
    };
    names.iter().map(|n| (track(n), reason.clone())).collect()
}

#[test]
fn songs_go_right_after_the_chosen_one_in_order() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.insert_after(Some(q.revision()), ids[1], tracks(&["x", "y"]))
        .unwrap();
    assert_eq!(titles(&q), ["a", "b", "x", "y", "c"]);
    assert_eq!(now(&q), "a");
    // Also when shuffled: they follow the song in the original order too.
    let (mut q, ids) = queue_of(&["a", "b", "c", "d"]);
    q.set_shuffle(None, ShuffleMode::Tracks, 7).unwrap();
    q.insert_after(None, ids[2], tracks(&["x"])).unwrap();
    let shuffled = titles(&q);
    let at = shuffled.iter().position(|t| t == "c").unwrap();
    assert_eq!(shuffled[at + 1], "x");
    q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    assert_eq!(titles(&q), ["a", "b", "c", "x", "d"]);

    let stale = q.insert_after(Some(0), ids[2], tracks(&["z"]));
    assert!(matches!(stale, Err(Error::StaleRevision { .. })));
    let gone = q.insert_after(None, QueueEntryId(999), tracks(&["z"]));
    assert!(matches!(gone, Err(Error::NotFound { .. })));
}

#[test]
fn stops_after_the_song_and_play_goes_on_with_the_next() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.set_point(None, Some(QueuePoint::StopAfter(ids[1])))
        .unwrap();
    assert_eq!(q.planned_next(), Some(ids[1]));
    assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[1]));
    assert_eq!(q.planned_next(), None, "nothing to preload before a stop");
    assert_eq!(q.advance(Trigger::Ended), Advance::Stop);
    assert_eq!(titles(&q), ["a", "b", "c"], "nothing was removed");
    assert_eq!(now(&q), "c");
    assert_eq!(q.point(), None, "it stops once");
}

#[test]
fn next_goes_past_a_stop_but_an_unplayable_song_does_not() {
    for (trigger, expected) in [(Trigger::Skip, false), (Trigger::Unplayable, true)] {
        let (mut q, ids) = queue_of(&["a", "b"]);
        q.set_point(None, Some(QueuePoint::StopAfter(ids[0])))
            .unwrap();
        assert_eq!(q.advance(trigger) == Advance::Stop, expected, "{trigger:?}");
        assert_eq!(now(&q), "b");
        assert_eq!(q.point(), None);
    }
}

#[test]
fn a_stop_wins_over_repeat_and_radio() {
    for repeat in [RepeatMode::One, RepeatMode::All, RepeatMode::Count(2)] {
        let (mut q, ids) = queue_of(&["a"]);
        q.set_repeat(None, repeat).unwrap();
        q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
        q.set_point(None, Some(QueuePoint::StopAfter(ids[0])))
            .unwrap();
        assert_eq!(q.advance(Trigger::Ended), Advance::Stop, "{repeat:?}");
    }
}

#[test]
fn repeating_a_song_waits_until_the_point_is_gone() {
    for repeat in [RepeatMode::One, RepeatMode::Count(3)] {
        let (mut q, ids) = queue_of(&["a", "b", "c"]);
        q.set_repeat(None, repeat).unwrap();
        q.set_point(None, Some(QueuePoint::LoopTo(ids[1]))).unwrap();
        for next in [ids[1], ids[0], ids[1]] {
            assert_eq!(q.planned_next(), Some(next), "{repeat:?}");
            assert_eq!(q.advance(Trigger::Ended), Advance::Play(next));
        }
        q.set_point(None, None).unwrap();
        assert_eq!(q.planned_next(), None);
        assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[1]));

        // A stop further on is reached too, and then the song after it repeats.
        let (mut q, ids) = queue_of(&["a", "b", "c"]);
        q.set_repeat(None, repeat).unwrap();
        q.set_point(None, Some(QueuePoint::StopAfter(ids[1])))
            .unwrap();
        assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[1]));
        assert_eq!(q.advance(Trigger::Ended), Advance::Stop);
        assert_eq!(now(&q), "c");
        assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[2]));
    }
}

#[test]
fn loops_from_the_first_song_up_to_the_chosen_one() {
    let (mut q, ids) = queue_of(&["a", "b", "c", "d"]);
    q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
    q.set_point(None, Some(QueuePoint::LoopTo(ids[1]))).unwrap();
    let mut heard = vec![now(&q)];
    for _ in 0..4 {
        let planned = q.planned_next();
        let Advance::Play(e) = q.advance(Trigger::Ended) else {
            panic!("the loop ended");
        };
        assert_eq!(planned, Some(e), "the preloaded song is the one that plays");
        heard.push(now(&q));
    }
    assert_eq!(heard, ["a", "b", "a", "b", "a"]);
    assert_eq!(titles(&q), ["a", "b", "c", "d"]);
    assert!(!q.wants_radio(99), "a loop needs no more songs");

    // Taking it away, or choosing a later song, plays on.
    q.set_point(None, None).unwrap();
    q.set_current(ids[1]).unwrap();
    assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[2]));
    let past = q.set_point(None, Some(QueuePoint::LoopTo(ids[0])));
    assert!(matches!(past, Err(Error::Invalid { .. })), "{past:?}");
    q.set_current(ids[0]).unwrap();
    q.set_point(None, Some(QueuePoint::LoopTo(ids[1]))).unwrap();
    q.set_current(ids[3]).unwrap();
    assert_eq!(q.point(), None, "leaving the loop ends it");
}

#[test]
fn a_loop_of_one_song_repeats_it() {
    let (mut q, ids) = queue_of(&["a", "b"]);
    q.set_point(None, Some(QueuePoint::LoopTo(ids[0]))).unwrap();
    for _ in 0..3 {
        assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[0]));
    }
}

#[test]
fn the_point_follows_its_song_and_survives_its_removal() {
    let (mut q, ids) = queue_of(&["a", "b", "c", "d"]);
    q.set_point(None, Some(QueuePoint::StopAfter(ids[1])))
        .unwrap();
    q.move_entry(None, ids[1], 3).unwrap();
    assert_eq!(q.point(), Some(QueuePoint::StopAfter(ids[1])));
    q.remove(None, ids[1]).unwrap();
    assert_eq!(q.point(), Some(QueuePoint::StopAfter(ids[3])));

    // Removing the last song of a loop while it plays starts the shorter loop again.
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.set_current(ids[1]).unwrap();
    q.set_point(None, Some(QueuePoint::LoopTo(ids[1]))).unwrap();
    q.remove(None, ids[1]).unwrap();
    assert_eq!(now(&q), "a");
    assert_eq!(q.point(), Some(QueuePoint::LoopTo(ids[0])));

    q.clear(None).unwrap();
    assert_eq!(q.point(), None);
}

#[test]
fn shuffling_keeps_the_songs_before_the_point_before_it() {
    let names: Vec<String> = (0..20).map(|i| i.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for mode in [ShuffleMode::Tracks, ShuffleMode::Albums] {
        for seed in 0..20 {
            let (mut q, ids) = queue_of(&names);
            q.set_point(None, Some(QueuePoint::LoopTo(ids[9]))).unwrap();
            q.set_shuffle(None, mode, seed).unwrap();
            let t = titles(&q);
            assert_eq!(t[9], "9");
            assert!(t[..9].iter().all(|t| t.parse::<u32>().unwrap() < 9));
            assert_eq!(t.len(), 20);
        }
    }
}

#[test]
fn linked_playlists_play_in_turn_ahead_of_suggestions() {
    let (mut q, _) = queue_of(&["a"]);
    q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
    q.append_picks(radio(&["r"]));
    let b = q.link_playlist(None, list("B")).unwrap();
    let c = q.link_playlist(None, list("C")).unwrap();
    assert!(!q.wants_radio(99));
    assert!(q.wants_linked(1), "radio picks don't count as left to play");
    assert_eq!(q.planned_next(), None);
    assert_eq!(q.advance(Trigger::Ended), Advance::NeedLinked);
    assert!(q.load_linked(b, tracks(&["b1", "b2"]), &[]));
    assert_eq!(titles(&q), ["a", "b1", "b2", "r"]);
    assert!(matches!(q.advance(Trigger::Skip), Advance::Play(_)));
    assert_eq!(now(&q), "b1");
    assert!(!q.wants_linked(1));
    assert!(!q.load_linked(b, tracks(&["again"]), &[]), "loaded once");

    // When C can't be loaded, the music goes on with what there is, and C stays.
    q.advance(Trigger::Skip);
    assert_eq!(q.advance(Trigger::Ended), Advance::NeedLinked);
    assert!(matches!(
        q.advance_past_linked(Trigger::Skip),
        Advance::Play(_)
    ));
    assert_eq!(now(&q), "r");
    assert_eq!(q.linked_playlists()[0].id, c);
}

#[test]
fn linked_playlists_are_reordered_removed_and_part_of_repeat_all() {
    let (mut q, ids) = queue_of(&["a"]);
    q.set_repeat(None, RepeatMode::All).unwrap();
    let l: Vec<u64> = ["B", "C", "D"]
        .iter()
        .map(|n| q.link_playlist(None, list(n)).unwrap())
        .collect();
    q.move_linked_playlist(None, l[2], 0).unwrap();
    q.unlink_playlist(None, l[0]).unwrap();
    let order: Vec<u64> = q.linked_playlists().iter().map(|l| l.id).collect();
    assert_eq!(order, [l[2], l[1]]);
    assert!(q.unlink_playlist(None, l[0]).is_err());
    assert_eq!(q.advance(Trigger::Ended), Advance::NeedLinked);
    q.load_linked(l[2], tracks(&["d"]), &[]);
    q.load_linked(l[1], tracks(&["c"]), &[]);
    q.advance(Trigger::Skip);
    q.advance(Trigger::Ended);
    assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[0]));
    q.link_playlist(None, list("E")).unwrap();
    q.clear(None).unwrap();
    assert!(q.linked_playlists().is_empty());
}

#[test]
fn a_queue_saved_by_an_older_version_still_loads() {
    let (mut q, _) = queue_of(&["a", "b"]);
    q.link_playlist(None, list("B")).unwrap();
    let mut old = serde_json::to_value(&q).unwrap();
    old.as_object_mut().unwrap().remove("point").unwrap();
    old.as_object_mut().unwrap().remove("linked").unwrap();
    let q: Queue = serde_json::from_value(old).unwrap();
    assert_eq!(titles(&q), ["a", "b"]);
    assert!(q.linked_playlists().is_empty());
}

/// Any mix of edits keeps the point on a queued song that is still to come.
#[test]
fn random_edits_never_leave_a_point_behind() {
    let mut rng = 0x2545_F491_4F6C_DD1D_u64;
    let mut pick = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % n as u64) as usize
    };
    for _ in 0..300 {
        let (mut q, _) = queue_of(&["a", "b", "c", "d", "e"]);
        for step in 0..60 {
            let s = q.snapshot();
            let any = |k: usize| s.entries.get(k).map(|e| e.id);
            let len = s.entries.len().max(1);
            let e = any(pick(len));
            let _ = match (pick(11), e) {
                (0, Some(e)) => q.remove(None, e),
                (1, Some(e)) => q.move_entry(None, e, pick(len)),
                (2, Some(e)) => q.set_current(e),
                (3, Some(e)) => q.set_point(None, Some(QueuePoint::StopAfter(e))),
                (4 | 5, Some(e)) => q.set_point(None, Some(QueuePoint::LoopTo(e))),
                (6, Some(e)) => q
                    .insert_after(None, e, tracks(&[&format!("n{step}")]))
                    .map(|_| ()),
                (7, _) => q.set_shuffle(None, ShuffleMode::Tracks, step),
                (8, _) => q.set_shuffle(None, ShuffleMode::Off, 0),
                (9, _) => q.set_repeat(
                    None,
                    [RepeatMode::Off, RepeatMode::All, RepeatMode::One][pick(3)],
                ),
                _ => {
                    q.advance([Trigger::Ended, Trigger::Skip, Trigger::Unplayable][pick(3)]);
                    Ok(())
                }
            };
            let s = q.snapshot();
            if let Some(p) = s.point {
                let at = s.entries.iter().position(|e| Some(e.id) == q.point_entry());
                let now = s.entries.iter().position(|e| Some(e.id) == s.current);
                assert!(at.is_some(), "the point is on a queued song");
                let wraps = s.repeat == RepeatMode::All && matches!(p, QueuePoint::StopAfter(_));
                assert!(wraps || now.is_none() || at >= now);
            }
        }
    }
}

// ---- with the engine -----------------------------------------------------------------------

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
        if t.local() == "gone" {
            return Err(Error::Unavailable {
                reason: UnavailableReason::Other,
            });
        }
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

/// Playlist `X` holds `X1` and `X2`; `empty` nothing; `deleted` doesn't exist.
struct Source {
    id: SourceId,
    offline: Arc<AtomicBool>,
    /// While set, a playlist's songs are on their way.
    slow: Arc<AtomicBool>,
}

impl Source {
    fn check(&self, id: &PlaylistId) -> Result<()> {
        if self.offline.load(SeqCst) {
            return Err(Error::Offline);
        }
        if id.local() == "deleted" {
            return Err(Error::NotFound {
                what: "playlist".into(),
            });
        }
        Ok(())
    }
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
        Ok(track(id.local()))
    }
    async fn radio(&self, _: &TrackId, _: Option<&Continuation>) -> Result<Page<Track>> {
        Ok(Page::last(tracks(&["r1", "r2", "r3"])))
    }
    async fn playlist(&self, id: &PlaylistId) -> Result<Playlist> {
        if id.local() != "deleted" {
            self.check(id)?;
        }
        Ok(list(id.local()))
    }
    async fn playlist_tracks(
        &self,
        id: &PlaylistId,
        _: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        while self.slow.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        self.check(id)?;
        let n = id.local();
        Ok(Page::last(if n == "empty" {
            vec![]
        } else {
            tracks(&[&format!("{n}1"), &format!("{n}2")])
        }))
    }
}

struct App {
    e: Engine,
    cmds: PlayerCommands,
    offline: Arc<AtomicBool>,
    slow: Arc<AtomicBool>,
}

fn open(dir: &Path, off: Option<Feature>) -> App {
    let features = Feature::ALL.iter().copied().filter(|f| Some(*f) != off);
    let offline = Arc::new(AtomicBool::new(false));
    let slow = Arc::new(AtomicBool::new(false));
    let reg = Registry::new()
        .with_features(features.collect())
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(Arc::new(Source {
            id: SourceId::new("fake").unwrap(),
            offline: offline.clone(),
            slow: slow.clone(),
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
        offline,
        slow,
    }
}

fn pid(n: &str) -> PlaylistId {
    format!("fake:{n}").parse().unwrap()
}

impl App {
    async fn play(&self, names: &[&str]) {
        let ids: Vec<TrackId> = tracks(names).into_iter().map(|t| t.id).collect();
        self.e.play_tracks(&ids, 0).await.unwrap();
    }

    fn entry(&self, title: &str) -> QueueEntryId {
        let q = self.e.queue_snapshot();
        q.entries
            .iter()
            .find(|e| e.track.title == title)
            .unwrap()
            .id
    }

    fn titles(&self) -> Vec<String> {
        let q = self.e.queue_snapshot();
        q.entries.into_iter().map(|e| e.track.title).collect()
    }

    fn now(&self) -> String {
        let q = self.e.queue_snapshot();
        let e = q.entries.iter().find(|e| Some(e.id) == q.current);
        e.unwrap().track.title.clone()
    }

    async fn song_ends(&self) {
        let entry = self.e.queue_snapshot().current.unwrap();
        self.e
            .on_player_event(PlayerEvent::Ended { entry })
            .await
            .unwrap();
    }

    async fn until(&self, what: &str, f: impl Fn(&App) -> bool) {
        for _ in 0..200 {
            if f(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never happened: {what}; queue {:?}", self.titles());
    }

    fn sent(&mut self) -> Vec<PlayerCommand> {
        std::iter::from_fn(|| self.cmds.0.try_recv().ok()).collect()
    }
}

fn loads(c: &[PlayerCommand]) -> usize {
    c.iter()
        .filter(|c| matches!(c, PlayerCommand::Load { .. }))
        .count()
}

#[tokio::test]
async fn the_music_stops_after_the_song_and_play_continues_even_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = open(dir.path(), None);
    a.play(&["a", "b", "c"]).await;
    let b = a.entry("b");
    a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::StopAfter(b))))
        .unwrap();
    a.song_ends().await;
    assert_eq!(a.now(), "b");
    let entry = a.e.queue_snapshot().current.unwrap();
    a.e.on_player_event(PlayerEvent::Position {
        entry,
        position_ms: 170_000,
        sampled_at_unix_ms: 0,
    })
    .await
    .unwrap();
    a.sent();
    a.song_ends().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let sent = a.sent();
    assert_eq!(loads(&sent), 0, "{sent:?}");
    assert!(sent.iter().any(|c| matches!(c, PlayerCommand::Stop)));
    assert_eq!(a.e.playback_state(), PlaybackState::Idle);
    assert_eq!(a.titles(), ["a", "b", "c"]);

    drop(a);
    let mut a = open(dir.path(), None);
    a.e.resume();
    a.until("c loads", |a| a.e.playback_state() != PlaybackState::Idle)
        .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let start = a.sent().into_iter().find_map(|c| match c {
        PlayerCommand::Load { start_ms, .. } => Some(start_ms),
        _ => None,
    });
    assert_eq!((a.now().as_str(), start), ("c", Some(0)));
}

#[tokio::test]
async fn an_unplayable_last_song_still_stops_there() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["a", "gone", "c"]).await;
    let gone = a.entry("gone");
    a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::StopAfter(gone))))
        .unwrap();
    a.song_ends().await;
    assert_eq!(a.e.playback_state(), PlaybackState::Idle);
    assert_eq!(a.now(), "c");
}

#[tokio::test]
async fn a_stop_set_after_the_player_moved_on_pauses() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = open(dir.path(), None);
    a.play(&["a", "b"]).await;
    let (first, second) = (a.entry("a"), a.entry("b"));
    a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::StopAfter(first))))
        .unwrap();
    a.sent();
    a.e.on_player_event(PlayerEvent::AdvancedTo { entry: second })
        .await
        .unwrap();
    assert!(
        a.sent().iter().any(|c| matches!(c, PlayerCommand::Pause)),
        "the next song must not play on"
    );
}

#[tokio::test]
async fn linked_playlists_follow_each_other_and_then_radio() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.play(&["a", "b", "c"]).await;
    for n in ["B", "empty", "deleted", "C"] {
        a.e.link_playlist(&pid(n)).await.unwrap();
    }
    let linked = a.e.queue_snapshot().linked;
    assert_eq!(linked[0].playlist.title, "List B");
    assert_eq!(a.titles().len(), 3, "not loaded before it is needed");
    let mut heard = vec![a.now()];
    for _ in 0..7 {
        a.song_ends().await;
        heard.push(a.now());
    }
    assert_eq!(heard, ["a", "b", "c", "B1", "B2", "C1", "C2", "r1"]);
    let q = a.e.queue_snapshot();
    assert!(q.linked.is_empty());
    let c1 = q.entries.iter().find(|e| e.track.title == "C1").unwrap();
    assert_eq!(c1.origin, EntryOrigin::Manual);
}

#[tokio::test]
async fn a_playlist_that_cannot_load_now_stays_linked() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["a", "b", "c"]).await;
    a.e.link_playlist(&pid("B")).await.unwrap();
    a.offline.store(true, SeqCst);
    for _ in 0..3 {
        a.song_ends().await;
    }
    assert_eq!(a.e.playback_state(), PlaybackState::Idle);
    assert_eq!(a.e.queue_snapshot().linked.len(), 1);

    // It is part of the saved queue too, and loads when the network is back.
    drop(a);
    let a = open(dir.path(), None);
    assert_eq!(a.e.queue_snapshot().linked.len(), 1);
    a.e.resume();
    a.until("B loads", |a| a.titles().contains(&"B1".into()))
        .await;
}

#[tokio::test]
async fn a_kept_playlist_works_offline_and_follows_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.follow_playlist(&pid("B")).await.unwrap();
    a.offline.store(true, SeqCst);
    assert_eq!(a.e.playlist(&pid("B")).await.unwrap().tracks.len(), 2);
    assert!(a.e.playlist(&pid("C")).await.is_err());
    a.e.link_playlist(&pid("B")).await.unwrap();
    a.until("B loads into the empty queue", |a| {
        a.titles() == ["B1", "B2"]
    })
    .await;

    let kept = a.e.library_playlists().unwrap();
    assert_eq!(kept.len(), 1);
    assert!(!kept[0].own);
    a.offline.store(false, SeqCst);
    let copy = a.e.duplicate_playlist(&pid("B")).await.unwrap();
    let copy = a.e.library_playlist(&copy).unwrap();
    assert!(copy.own);
    assert_eq!(copy.playlist.title, "List B");
    assert_eq!(copy.entries.len(), 2);
    a.e.library().unfollow_playlist(&pid("B")).unwrap();
    assert_eq!(a.e.library_playlists().unwrap().len(), 1);
}

#[tokio::test]
async fn a_selection_becomes_a_playlist_and_a_removed_song_makes_way() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = open(dir.path(), None);
    let picked = [track("c").id, track("a").id];
    let id = a.e.create_playlist("Picked", &picked).await.unwrap();
    let made = a.e.library_playlist(&id).unwrap();
    let songs: Vec<_> = made.entries.iter().map(|e| e.track.id.clone()).collect();
    assert_eq!(
        (made.playlist.title.as_str(), songs),
        ("Picked", picked.to_vec())
    );
    assert!(a.e.create_playlist(" ", &picked).await.is_err());
    assert_eq!(a.e.library_playlists().unwrap().len(), 1);

    a.play(&["a", "b", "c", "d"]).await;
    let ids: Vec<_> = (a.e.queue_snapshot().entries.iter())
        .map(|e| e.id)
        .collect();
    a.e.edit_queue(|q| q.group_entries(None, &[ids[3], ids[2]]))
        .unwrap();
    a.sent();
    a.e.edit_queue(|q| q.remove_entries(None, &ids[..2]))
        .unwrap();
    assert_eq!(a.now(), "d");
    // It loads in the background, and can't end before that.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while loads(&a.sent()) == 0 {
        assert!(std::time::Instant::now() < deadline, "d never loaded");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    a.e.edit_queue(|q| q.undo_edit(None)).unwrap();
    assert_eq!(a.now(), "d", "what plays goes on");
    assert_eq!(a.e.queue_snapshot().entries.len(), 4);
    a.song_ends().await;
    assert_eq!(a.now(), "c");
}

#[tokio::test]
async fn a_playlist_has_groups_and_undo_and_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let songs = ["a", "b", "c", "d", "e"].map(|n| track(n).id);
    let id = {
        let a = open(dir.path(), None);
        let id = a.e.create_playlist("Mine", &songs).await.unwrap();
        let ids: Vec<_> = {
            let v = a.e.library_playlist(&id).unwrap();
            v.entries.iter().map(|e| e.id.unwrap()).collect()
        };
        let q = |i: usize| QueueEntryId(ids[i].0 as u64);
        let g =
            (a.e.edit_playlist(&id, 1, |p| p.group_entries(None, &[q(3), q(1)]))).unwrap();
        a.e.edit_playlist(&id, 2, |p| p.rename_group(None, g, "Duo"))
            .unwrap();
        assert_eq!(playlist_in_short(&a, &id), "ac[Duo:db]e");
        // Removing and undoing, also after a song was added.
        a.e.edit_playlist(&id, 3, |p| p.remove_entries(None, &[q(0), q(3)]))
            .unwrap();
        assert_eq!(playlist_in_short(&a, &id), "cbe", "one song isn't a group");
        a.e.add_to_playlist(&id, &[track("x").id], 4).await.unwrap();
        a.e.edit_playlist(&id, 5, |p| p.undo_edit(None)).unwrap();
        assert_eq!(playlist_in_short(&a, &id), "ac[Duo:db]ex");
        assert!(a.e.edit_playlist(&id, 6, |p| p.undo_edit(None)).is_err());
        let stale =
            a.e.edit_playlist(&id, 5, |p| p.move_entries(None, &[q(0)], 0));
        assert!(matches!(stale, Err(Error::StaleRevision { current: 6 })));
        a.e.edit_playlist(&id, 6, |p| p.move_entries(None, &[q(3), q(1)], 0))
            .unwrap();

        // Another playlist takes the freed ID before the undo.
        let last = a.e.library_playlist(&id).unwrap().entries[5].id.unwrap();
        a.e.edit_playlist(&id, 7, |p| {
            p.remove_entries(None, &[QueueEntryId(last.0 as u64)])
        })
        .unwrap();
        a.e.create_playlist("Other", &songs[..1]).await.unwrap();
        a.e.edit_playlist(&id, 8, |p| p.undo_edit(None)).unwrap();
        assert_eq!(playlist_in_short(&a, &id), "[Duo:db]acex");
        id
    };
    // They are there after a restart, in a copy, and when it plays.
    let a = open(dir.path(), None);
    assert_eq!(playlist_in_short(&a, &id), "[Duo:db]acex");
    let copy = a.e.duplicate_playlist(&id).await.unwrap();
    assert_eq!(playlist_in_short(&a, &copy), "[Duo:db]acex");
    a.play(&["d", "b", "a"]).await;
    a.e.group_like_playlist(&id).unwrap();
    let s = a.e.queue_snapshot();
    assert_eq!(
        (s.groups.len(), s.groups[0].name.as_deref()),
        (1, Some("Duo"))
    );
    assert_eq!(s.groups[0].entries, [s.entries[0].id, s.entries[1].id]);
    // Linked behind the queue, too.
    a.play(&["z"]).await;
    a.e.link_playlist(&id).await.unwrap();
    a.song_ends().await;
    assert_eq!(
        (a.now().as_str(), a.e.queue_snapshot().groups.len()),
        ("d", 1)
    );

    let g = a.e.library_playlist(&copy).unwrap().groups[0].id;
    let rev = a.e.library_playlist(&copy).unwrap().revision;
    a.e.edit_playlist(&copy, rev, |p| p.ungroup(None, g, None))
        .unwrap();
    assert_eq!(
        playlist_in_short(&a, &copy),
        "abcdex",
        "back where they were"
    );
}

fn playlist_in_short(a: &App, id: &PlaylistId) -> String {
    let v = a.e.library_playlist(id).unwrap();
    let mut out = String::new();
    for e in &v.entries {
        let g = v.groups.iter().find(|g| g.entries.contains(&e.id.unwrap()));
        if let Some(g) = g.filter(|g| g.entries[0] == e.id.unwrap()) {
            out += &format!("[{}:", g.name.as_deref().unwrap_or_default());
        }
        out += &e.track.title;
        if g.is_some_and(|g| *g.entries.last().unwrap() == e.id.unwrap()) {
            out.push(']');
        }
    }
    out
}

#[tokio::test]
async fn an_own_playlist_plays_links_and_serves_as_the_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    let id = a.e.library().create_playlist("Mine").unwrap();
    a.e.add_to_playlist(&id, &[track("m1").id, track("m2").id], 0)
        .await
        .unwrap();
    let stale = a.e.add_to_playlist(&id, &[track("m3").id], 0).await;
    assert!(matches!(stale, Err(Error::StaleRevision { .. })));
    assert_eq!(a.e.playlist(&id).await.unwrap().tracks.len(), 2);

    a.play(&["a"]).await;
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Fallback(id.clone())))
        .unwrap();
    a.song_ends().await;
    assert_eq!(a.now(), "m1");

    a.play(&["a"]).await;
    a.e.link_playlist(&id).await.unwrap();
    a.song_ends().await;
    assert_eq!(a.now(), "m1");
}

#[tokio::test]
async fn disliked_and_blocked_suggestions_leave_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.play(&["a"]).await;
    a.until("radio", |a| a.titles().len() == 4).await;
    a.e.library().like(&track("r1")).unwrap();
    a.e.dislike(&track("r1").id).await.unwrap();
    a.e.block_track(&track("r2").id).unwrap();
    assert_eq!(a.titles(), ["a", "r3"]);
    assert!(!a.e.library().is_liked(&track("r1").id).unwrap());
    // The song playing and songs the listener queued stay.
    a.e.dislike(&track("a").id).await.unwrap();
    assert_eq!(a.now(), "a");
    // Liking it after all takes the dislike back.
    a.e.library().like(&track("r1")).unwrap();
    let left: Vec<TrackId> = a.e.library().disliked().unwrap();
    assert_eq!(left, [track("a").id]);
}

/// `like` with another title and ID, as another upload of the same song has.
fn upload(id: &str, title: &str, like: &Track) -> Track {
    Track {
        id: format!("fake:{id}").parse().unwrap(),
        title: title.into(),
        ..like.clone()
    }
}

#[tokio::test]
async fn banning_one_upload_keeps_every_version_out() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    let video = upload("v1", "r1 (Official Video)", &track("r1"));
    a.e.remember(std::slice::from_ref(&video));
    let ban = a.e.block_track(&video.id).unwrap();
    a.play(&["a"]).await;
    a.until("radio", |a| a.titles().len() == 3).await;
    assert_eq!(a.titles(), ["a", "r2", "r3"]);
    // The listener can still play it, and gets it back by unbanning.
    a.play(&["r1"]).await;
    assert_eq!(a.now(), "r1");
    a.e.library().unblock(ban).unwrap();
    a.play(&["b"]).await;
    a.until("all of radio", |a| a.titles().len() == 4).await;

    // A song they like stays, whatever it resembles.
    a.e.library().like(&track("r1")).unwrap();
    a.e.block_track(&video.id).unwrap();
    assert_eq!(a.titles(), ["b", "r1", "r2", "r3"]);
}

#[tokio::test]
async fn the_fallback_playlist_leaves_out_banned_songs() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    let id = pid("X");
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Fallback(id.clone())))
        .unwrap();
    a.e.remember(&tracks(&["X1", "X2"]));
    a.e.block_track(&track("X1").id).unwrap();
    a.play(&["a"]).await;
    a.song_ends().await;
    assert_eq!(a.titles(), ["a", "X2"]);

    // One banned once it is waiting there leaves too.
    a.e.library()
        .unblock(a.e.library().blocks().unwrap()[0].id)
        .unwrap();
    a.play(&["b"]).await;
    a.song_ends().await;
    assert_eq!(a.titles(), ["b", "X1", "X2"]);
    a.e.block_track(&track("X2").id).unwrap();
    assert_eq!(a.titles(), ["b", "X1"]);
    // A playlist the listener plays is theirs.
    a.e.link_playlist(&id).await.unwrap();
    a.song_ends().await;
    assert_eq!(a.titles(), ["b", "X1", "X1", "X2"]);
}

#[tokio::test]
async fn a_ban_during_a_moment_reaches_the_queue_from_before() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.play(&["a"]).await;
    a.until("radio", |a| a.titles().len() == 4).await;
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.block_track(&track("r2").id).unwrap();
    a.e.stop_moment().unwrap();
    let after = a.titles();
    assert!(after.contains(&"r3".into()), "{after:?}");
    assert!(!after.contains(&"r2".into()), "{after:?}");
}

#[tokio::test]
async fn radio_plays_fewer_songs_by_disliked_artists() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    // Each radio song's artist is disliked for another song. About half of them stay out,
    // the same ones all day.
    for r in ["r1", "r2", "r3"] {
        let other = upload(&format!("other-{r}"), "Other", &track(r));
        a.e.library().dislike(&other).unwrap();
    }
    a.play(&["a"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let first = a.titles();
    a.play(&["a"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(a.titles(), first);
    // Not when they like more by the artist than they dislike.
    for r in ["r1", "r2", "r3"] {
        let liked = upload(&format!("liked-{r}"), "Liked", &track(r));
        a.e.library().like(&liked).unwrap();
    }
    a.play(&["a"]).await;
    a.until("all of radio", |a| a.titles().len() == 4).await;
}

#[tokio::test]
async fn a_moment_gives_the_linked_playlists_back() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["a", "b", "c", "d"]).await;
    a.e.link_playlist(&pid("B")).await.unwrap();
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    assert!(a.e.queue_snapshot().linked.is_empty());
    a.e.stop_moment().unwrap();
    assert_eq!(a.e.queue_snapshot().linked.len(), 1);
}

#[tokio::test]
async fn a_playlist_linked_in_a_moment_belongs_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["a", "b", "c", "d"]).await;
    a.e.link_playlist(&pid("B")).await.unwrap();
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.link_playlist(&pid("C")).await.unwrap();
    a.until("C loads", |a| a.titles().contains(&"C1".into()))
        .await;
    let of = |a: &App, n: &str| {
        let q = a.e.queue_snapshot();
        q.entries.iter().find(|e| e.track.title == n).cloned()
    };
    assert!(
        of(&a, "C1").unwrap().in_moment,
        "it must not tune the taste"
    );
    a.e.stop_moment().unwrap();
    a.play(&["a"]).await;
    a.e.link_playlist(&pid("B")).await.unwrap();
    a.until("B loads", |a| a.titles().contains(&"B1".into()))
        .await;
    assert!(!of(&a, "B1").unwrap().in_moment);
}

#[tokio::test]
async fn switched_off_they_refuse_and_leave_nothing_behind() {
    let unsupported = |r: Result<()>| assert!(matches!(r, Err(Error::Unsupported { .. })), "{r:?}");
    let dir = tempfile::tempdir().unwrap();
    {
        let a = open(dir.path(), None);
        a.play(&["a", "b", "c"]).await;
        a.e.link_playlist(&pid("B")).await.unwrap();
        let b = a.entry("b");
        a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::LoopTo(b))))
            .unwrap();
    }
    let a = open(dir.path(), Some(Feature::QueuePoints));
    assert_eq!(a.e.queue_snapshot().point, None);
    let a = open(dir.path(), Some(Feature::LinkedPlaylists));
    assert!(a.e.queue_snapshot().linked.is_empty());
    unsupported(a.e.link_playlist(&pid("B")).await.map(|_| ()));
    let a = open(dir.path(), Some(Feature::Playlists));
    unsupported(a.e.follow_playlist(&pid("B")).await);
    unsupported(a.e.library_playlists().map(|_| ()));
    let a = open(dir.path(), Some(Feature::Dislikes));
    unsupported(a.e.dislike(&track("a").id).await);
    a.e.library().dislike(&track("r1")).unwrap();
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.play(&["a"]).await;
    a.until("radio offers a song disliked before", |a| {
        a.titles().contains(&"r1".into())
    })
    .await;
}

#[tokio::test]
async fn a_playlist_still_waiting_when_the_moment_ends_belongs_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["old"]).await;
    a.e.start_moment_from_songs(
        &tracks(&["m1", "m2", "m3", "m4", "m5"])
            .iter()
            .map(|t| t.id.clone())
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    a.e.link_playlist(&pid("C")).await.unwrap();
    assert_eq!(a.e.queue_snapshot().linked.len(), 1);
    a.e.stop_moment().unwrap();
    for _ in 0..6 {
        if a.now() == "C1" {
            break;
        }
        a.song_ends().await;
    }
    assert_eq!(a.now(), "C1");
    let entry = a.entry("C1");
    a.e.on_player_event(PlayerEvent::State {
        entry: Some(entry),
        state: PlaybackState::Playing,
    })
    .await
    .unwrap();
    for position_ms in [0, 40_000] {
        a.e.on_player_event(PlayerEvent::Position {
            entry,
            position_ms,
            sampled_at_unix_ms: 1_000_000 + position_ms,
        })
        .await
        .unwrap();
    }
    let events = a.e.library().history(None, 100).unwrap();
    assert!(
        !events.iter().any(|e| e.event.track == track("C1").id),
        "C1 reached history"
    );
}

#[tokio::test]
async fn switching_to_a_moment_without_songs_keeps_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["old", "old2"]).await;
    a.e.start_moment_from_songs(&[track("m1").id])
        .await
        .unwrap();
    a.e.start_moment_from_songs(&[]).await.unwrap();
    a.e.stop_moment().unwrap();
    assert!(a.titles().contains(&"old2".into()), "got {:?}", a.titles());
}

#[tokio::test]
async fn a_dislike_in_a_moment_is_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["old"]).await;
    a.e.start_moment_from_songs(&[track("m1").id])
        .await
        .unwrap();
    a.e.dislike(&track("m1").id).await.unwrap();
    a.e.stop_moment().unwrap();
    assert!(!a.e.library().disliked().unwrap().contains(&track("m1").id));
}

#[tokio::test]
async fn where_a_playlist_was_linked_decides_wherever_it_loads() {
    let dir = tempfile::tempdir().unwrap();
    let marked = |a: &App, n: &str| {
        let q = a.e.queue_snapshot();
        q.entries
            .iter()
            .find(|e| e.track.title == n)
            .map(|e| e.in_moment)
    };
    let picks: Vec<_> = tracks(&["m1", "m2", "m3", "m4"])
        .iter()
        .map(|t| t.id.clone())
        .collect();
    {
        let a = open(dir.path(), None);
        a.play(&["a", "b", "c", "d"]).await;
        a.e.link_playlist(&pid("B")).await.unwrap();
        // Waiting for the first pick, the listener's own queue goes on.
        a.e.start_moment_from_songs(&[]).await.unwrap();
        for _ in 0..3 {
            a.song_ends().await;
        }
        a.until("B loads", |a| marked(a, "B1").is_some()).await;
        assert_eq!(marked(&a, "B1"), Some(false), "linked before");
        a.e.link_playlist(&pid("A")).await.unwrap();
        a.e.start_moment_from_songs(&picks).await.unwrap();
        a.e.link_playlist(&pid("C")).await.unwrap();
    }
    let mut a = open(dir.path(), None);
    a.e.stop_moment().unwrap();
    let left = a.e.queue_snapshot().linked;
    assert!(
        left.iter()
            .any(|l| l.playlist.id == pid("C") && l.in_moment)
    );
    a.e.resume();
    while loads(&a.sent()) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    for _ in 0..12 {
        a.song_ends().await;
        if a.now() == "C1" {
            break;
        }
    }
    assert_eq!(marked(&a, "C1"), Some(true), "after the end and a restart");
}

#[tokio::test]
async fn a_playlist_being_fetched_when_the_moment_ends_belongs_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.e.start_moment_from_songs(&[track("m1").id])
        .await
        .unwrap();
    a.slow.store(true, SeqCst);
    a.e.link_playlist(&pid("C")).await.unwrap();
    assert_eq!(a.e.queue_snapshot().linked.len(), 1);
    a.e.stop_moment().unwrap();
    a.slow.store(false, SeqCst);
    a.until("C loads", |a| a.titles().contains(&"C1".into()))
        .await;
    let q = a.e.queue_snapshot();
    let c = q.entries.iter().find(|e| e.track.title == "C1").unwrap();
    assert!(c.in_moment);
}

#[tokio::test]
async fn the_next_moment_leaves_a_shared_song_and_its_stop_alone() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), None);
    a.play(&["a", "b"]).await;
    let first = a.entry("a");
    a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::StopAfter(first))))
        .unwrap();
    a.e.start_moment_from_songs(&[track("a").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    assert_eq!(
        a.e.queue_snapshot().point,
        Some(QueuePoint::StopAfter(first))
    );
}
