//! Moment mode: plays for a description or for picked songs, writes nothing about it
//! into the listener's taste, and goes back afterwards.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::moment::{MAX_PICKS, MOMENT_IDLE_MS, MOMENT_LEN};
use music_engine::{
    EndBehaviour, Engine, EntryOrigin, MomentKind, PlayerCommands, QueuePoint, Registry,
    RepeatMode, ShuffleMode,
};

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
        Ok(ResolvedStream {
            url: format!("https://example.invalid/{}", t.local()),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: None,
            content_length: None,
            expires_at_unix_ms: None,
            fetch: FetchStrategy::Whole,
            loudness_db: None,
            resolved_by: "fake".into(),
        })
    }
}

/// Every playlist search returns the same titles; list `L` holds songs `L-0`..`L-59`.
/// The radio of `x` is `x-like`, then songs every radio has.
struct Source(SourceId, Arc<AtomicBool>);

const LISTS: &[&str] = &[
    "Mollywood Party",
    "K-Pop Party",
    "Malayalam Hits 2024",
    "Chill Rap",
];

const BY_LISTENERS: &[&str] = &["old malayalam gems"];

impl Source {
    fn answer(&self) -> Result<()> {
        if self.1.load(SeqCst) {
            Err(Error::Offline)
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.0
    }
    fn display_name(&self) -> &str {
        "Fake"
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: true,
            radio: true,
            playlists: true,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        Ok(track(id.local()))
    }
    async fn search(&self, q: &SearchQuery) -> Result<Page<SearchItem>> {
        self.answer()?;
        let lists = match q.kind {
            SearchKind::Playlists => LISTS,
            SearchKind::ListenerPlaylists => BY_LISTENERS,
            _ => return Ok(Page::last(vec![SearchItem::Track(track("hit"))])),
        };
        Ok(Page::last(
            lists
                .iter()
                .enumerate()
                .map(|(i, title)| {
                    SearchItem::Playlist(Playlist {
                        id: format!("fake:{}{i}", if lists == LISTS { "" } else { "by" })
                            .parse()
                            .unwrap(),
                        title: (*title).into(),
                        owner: None,
                        description: None,
                        track_count: None,
                        artwork: vec![],
                        revision: None,
                    })
                })
                .collect(),
        ))
    }
    async fn playlist_tracks(
        &self,
        id: &PlaylistId,
        _: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        self.answer()?;
        Ok(Page::last(
            (0..60)
                .map(|i| track(&format!("{}-{i}", id.local())))
                .collect(),
        ))
    }
    async fn radio(&self, seed: &TrackId, _: Option<&Continuation>) -> Result<Page<Track>> {
        self.answer()?;
        let own = track(&format!("{}-like", seed.local()));
        Ok(Page::last(
            std::iter::once(own)
                .chain((0..30).map(|i| track(&format!("common{i}"))))
                .collect(),
        ))
    }
}

/// Every song has its own artist.
fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n,
        "artists": [{"id": format!("fake:by-{n}"), "name": format!("by {n}")}],
        "album": null, "duration_ms": null, "track_number": null, "disc_number": null,
        "year": null, "isrc": null, "artwork": [], "bpm": null, "loudness_db": null,
        "explicit": false
    }))
    .unwrap()
}

struct App {
    e: Engine,
    cmds: PlayerCommands,
    offline: Arc<AtomicBool>,
}

fn open_with(dir: &tempfile::TempDir, features: Features) -> App {
    let offline = Arc::new(AtomicBool::new(false));
    let source = Source(SourceId::new("fake").unwrap(), offline.clone());
    let reg = Registry::new()
        .with_features(features)
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(Arc::new(source))
        .unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.path().join("data"),
        cache_dir: dir.path().join("cache"),
        music_root: dir.path().join("music"),
        library_dirs: vec![],
    };
    let (e, cmds) = Engine::new(env, reg);
    App { e, cmds, offline }
}

fn open(dir: &tempfile::TempDir) -> App {
    open_with(dir, Features::default())
}

impl App {
    fn queue(&self) -> Vec<String> {
        let q = self.e.queue_snapshot();
        q.entries
            .iter()
            .map(|e| e.track.id.local().into())
            .collect()
    }
    fn playing(&self) -> String {
        let q = self.e.queue_snapshot();
        let e = q.entries.iter().find(|e| Some(e.id) == q.current).unwrap();
        e.track.id.local().into()
    }
    fn loads(&mut self) -> usize {
        let mut n = 0;
        while let Ok(c) = self.cmds.0.try_recv() {
            n += usize::from(matches!(c, PlayerCommand::Load { .. }));
        }
        n
    }
    /// The current song plays past the point where it counts as heard.
    async fn hear(&self) {
        let entry = self.e.queue_snapshot().current.unwrap();
        let state = PlaybackState::Playing;
        let entry_state = PlayerEvent::State {
            entry: Some(entry),
            state,
        };
        self.e.on_player_event(entry_state).await.unwrap();
        for position_ms in [0, 40_000] {
            self.e
                .on_player_event(PlayerEvent::Position {
                    entry,
                    position_ms,
                    sampled_at_unix_ms: 1_000_000 + position_ms,
                })
                .await
                .unwrap();
        }
    }
    fn heard(&self) -> usize {
        self.e.library().history(None, 100).unwrap().len()
    }
    async fn play(&self, ids: &[&str]) {
        let ids: Vec<_> = ids.iter().map(|i| track(i).id).collect();
        self.e.play_tracks(&ids, 0).await.unwrap();
    }
}

/// Waits for background queue work.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn a_description_plays_fitting_songs_and_leaves_no_trace() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    a.hear().await;
    assert_eq!(a.heard(), 1);
    a.loads();

    a.e.start_moment_from_words("malayalam celebration")
        .await
        .unwrap();
    let m = a.e.moment().unwrap();
    assert!(!m.loose);
    assert_eq!(a.loads(), 1, "plays right away");
    let q = a.queue();
    assert_eq!(q.len(), MOMENT_LEN);
    assert!(
        q.iter().all(|t| t.starts_with("0-")),
        "only Mollywood Party"
    );
    let home = a.e.home().await;
    assert_eq!(home.shelves[0].id, "me:moment");

    a.hear().await;
    a.e.next().await.unwrap();
    a.hear().await;
    assert_eq!(a.heard(), 1, "nothing heard in the moment is written down");

    a.e.stop_moment().unwrap();
    assert!(a.e.moment().is_none());
    assert_eq!(
        a.queue()[1..],
        ["mine1", "mine2"],
        "back to the queue from before"
    );
    assert_eq!(
        a.e.library().setting::<Option<u8>>("moment").unwrap(),
        Some(None)
    );
    a.e.next().await.unwrap();
    assert_eq!(a.playing(), "mine1");
    a.hear().await;
    assert_eq!(a.heard(), 2, "and listens count again");
}

#[tokio::test]
async fn a_moment_goes_on_past_its_first_songs() {
    let dir = tempfile::tempdir().unwrap();
    // Also in a build without radio.
    let a = open_with(&dir, Features::default().without(Feature::Radio));
    a.e.start_moment_from_words("malayalam party")
        .await
        .unwrap();
    let last = a.e.queue_snapshot().entries.last().unwrap().id;
    a.e.play_entry(last, 0).await.unwrap();
    until("more songs", || a.queue().len() == 60).await;
    let q = a.queue();
    assert_eq!(q.iter().collect::<std::collections::HashSet<_>>().len(), 60);
}

#[tokio::test]
async fn close_songs_are_marked_and_a_failure_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine"]).await;
    a.e.start_moment_from_words("sad malayalam").await.unwrap();
    assert!(a.e.moment().unwrap().loose);
    assert!(
        a.queue().iter().all(|t| t.starts_with("2-")),
        "Malayalam Hits"
    );
    a.e.start_moment_from_words("old malayalam songs for my parents")
        .await
        .unwrap();
    assert!(!a.e.moment().unwrap().loose);
    assert!(
        a.queue().iter().all(|t| t.starts_with("by0-")),
        "made by a listener"
    );
    a.e.start_moment_from_words("ghazal").await.unwrap();
    assert!(a.e.moment().unwrap().loose);
    assert!(
        a.queue().contains(&"hit".to_string()),
        "found by a plain search"
    );
    a.e.stop_moment().unwrap();
    assert!(
        a.queue().contains(&"mine".to_string()),
        "from before the first moment"
    );

    let before = a.queue();
    assert!(matches!(
        a.e.start_moment_from_words("some songs please").await,
        Err(Error::Invalid { .. })
    ));
    a.offline.store(true, SeqCst);
    assert!(matches!(
        a.e.start_moment_from_words("party").await,
        Err(Error::Offline)
    ));
    assert!(a.e.moment().is_none());
    assert_eq!(a.queue(), before);
}

#[tokio::test]
async fn picked_songs_decide_what_follows() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    a.e.start_moment_from_songs(&[]).await.unwrap();
    assert_eq!(
        a.queue(),
        ["mine1", "mine2"],
        "nothing changes until a pick"
    );
    a.hear().await;
    assert_eq!(a.heard(), 0, "but the mode is on");

    a.play(&["p1", "row", "row2"]).await;
    until("similar songs", || a.queue().len() > 2).await;
    let q = a.queue();
    assert_eq!(q[..2], ["p1", "p1-like"], "not the row around the pick");
    a.play(&["p2"]).await;
    until("similar songs", || a.queue().len() > 2).await;
    let q = a.queue();
    assert_eq!(
        q[..2],
        ["p2", "common0"],
        "what both picks share comes first"
    );
    let MomentKind::Songs(picks) = a.e.moment().unwrap().kind else {
        panic!()
    };
    assert_eq!(picks.len(), 2);
    for i in 0..9 {
        a.play(&[&format!("more{i}")]).await;
    }
    assert!(matches!(a.e.moment().unwrap().kind,
        MomentKind::Songs(p) if p.len() == MAX_PICKS));
    a.hear().await;
    assert_eq!(a.heard(), 0);
    a.e.stop_moment().unwrap();
    assert_eq!(a.queue()[1..], ["mine1", "mine2"]);
}

#[tokio::test]
async fn the_song_that_is_playing_can_be_the_pick() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    a.loads();
    a.e.start_moment_from_songs(&[track("mine1").id, track("p2").id])
        .await
        .unwrap();
    assert_eq!(a.loads(), 0, "it plays on");
    assert_eq!(a.queue()[..2], ["mine1", "p2"]);
    a.e.stop_moment().unwrap();
    assert_eq!(
        a.queue(),
        ["mine1", "p2", "mine2"],
        "and isn't played again"
    );
    assert_eq!(*a.e.queue_snapshot().entries.last().unwrap(), {
        let e = a.e.queue_snapshot().entries.pop().unwrap();
        assert_eq!(e.origin, EntryOrigin::Manual);
        e
    });
}

#[tokio::test]
async fn it_survives_a_restart_but_not_the_night() {
    let dir = tempfile::tempdir().unwrap();
    {
        let a = open(&dir);
        a.play(&["mine"]).await;
        a.e.start_moment_from_words("malayalam party")
            .await
            .unwrap();
    }
    {
        let a = open(&dir);
        assert!(a.e.moment().is_some());
        let mut stored: serde_json::Value = a.e.library().setting("moment").unwrap().unwrap();
        let at = stored["last_heard"].as_u64().unwrap();
        stored["last_heard"] = (at - MOMENT_IDLE_MS).into();
        a.e.library().set_setting("moment", &stored).unwrap();
        assert!(a.e.moment().is_none());
    }
    let a = open(&dir);
    assert_eq!(a.queue()[1..], ["mine"]);
    let mut end = None;
    a.e.edit_queue(|q| {
        end = Some(q.end_behaviour().clone());
        Ok(())
    })
    .unwrap();
    assert_eq!(end, Some(EndBehaviour::Stop), "as it was before");
}

#[tokio::test]
async fn with_nothing_queued_before_it_ends_in_made_for_you() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.e.set_taste_languages(vec!["ml".into()]).unwrap();
    a.e.start_moment_from_words("chill rap").await.unwrap();
    a.e.stop_moment().unwrap();
    until("Made for you", || {
        let q = a.e.queue_snapshot().entries;
        q.len() > 1
            && q[1..]
                .iter()
                .all(|e| e.reason.as_ref().is_some_and(|r| r.code == "mix"))
    })
    .await;
}

#[tokio::test]
async fn off_in_the_build_means_off() {
    let dir = tempfile::tempdir().unwrap();
    {
        let a = open(&dir);
        a.play(&["mine"]).await;
        a.e.start_moment_from_words("malayalam party")
            .await
            .unwrap();
    }
    let a = open_with(&dir, Features::default().without(Feature::MomentMode));
    assert!(a.e.moment().is_none());
    assert_eq!(a.queue()[1..], ["mine"]);
    assert!(a.e.start_moment_from_words("party").await.is_err());
    assert!(a.e.start_moment_from_songs(&[]).await.is_err());
    a.play(&["x"]).await;
    a.hear().await;
    assert_eq!(a.heard(), 1);
}

#[tokio::test]
async fn a_pick_started_in_a_moment_stays_out_of_taste() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine"]).await;
    a.e.start_moment_from_songs(&[track("pick").id])
        .await
        .unwrap();
    assert_eq!(a.playing(), "pick");
    a.e.stop_moment().unwrap();
    assert_eq!(a.playing(), "pick");
    a.hear().await;
    assert_eq!(
        a.heard(),
        0,
        "a song started inside the moment was written to history"
    );
}

#[tokio::test]
async fn songs_added_in_a_moment_stay_out_of_taste() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine"]).await;
    a.e.start_moment_from_songs(&[track("p1").id, track("p2").id])
        .await
        .unwrap();
    a.hear().await;
    a.e.stop_moment().unwrap();
    a.e.next().await.unwrap();
    assert_eq!(a.playing(), "p2");
    a.hear().await;
    assert_eq!(
        a.heard(),
        0,
        "a moment pick still queued after it ended was written to history"
    );
}

#[tokio::test]
async fn a_new_moment_after_a_long_break_keeps_the_first_queue() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    a.e.start_moment_from_words("malayalam party")
        .await
        .unwrap();
    let mut stored: serde_json::Value = a.e.library().setting("moment").unwrap().unwrap();
    let at = stored["last_heard"].as_u64().unwrap();
    stored["last_heard"] = (at - MOMENT_IDLE_MS).into();
    a.e.library().set_setting("moment", &stored).unwrap();
    // The app stayed open; five hours later another moment.
    a.e.start_moment_from_words("chill rap").await.unwrap();
    a.e.stop_moment().unwrap();
    let q = a.queue();
    assert!(
        q.contains(&"mine1".to_string()) && q.contains(&"mine2".to_string()),
        "own queue lost: {} songs, first {:?}",
        q.len(),
        &q[..q.len().min(4)]
    );
}

#[tokio::test]
async fn what_is_played_after_a_moment_counts_again() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1"]).await;
    a.e.start_moment_from_songs(&[track("mine1").id])
        .await
        .unwrap();
    a.e.stop_moment().unwrap();
    a.hear().await;
    assert_eq!(a.heard(), 0, "the playing song was a pick");
    a.play(&["mine1"]).await;
    a.hear().await;
    assert_eq!(a.heard(), 1, "played again on its own, it counts");
}

#[tokio::test]
async fn a_moment_left_on_overnight_ends_when_music_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1"]).await;
    a.e.start_moment_from_songs(&[track("p1").id, track("p2").id])
        .await
        .unwrap();
    let mut stored: serde_json::Value = a.e.library().setting("moment").unwrap().unwrap();
    let at = stored["last_heard"].as_u64().unwrap();
    stored["last_heard"] = (at - MOMENT_IDLE_MS).into();
    a.e.library().set_setting("moment", &stored).unwrap();
    a.e.resume();
    assert!(
        a.queue().contains(&"mine1".to_string()),
        "the queue is back"
    );
    a.play(&["morning"]).await;
    a.hear().await;
    assert_eq!(a.heard(), 1, "and listening counts again");
}

#[tokio::test]
async fn a_stop_point_comes_back_after_a_moment() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["a", "b", "c"]).await;
    let b = a.e.queue_snapshot().entries[1].id;
    a.e.edit_queue(|q| q.set_point(None, Some(music_engine::QueuePoint::StopAfter(b))))
        .unwrap();
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    let snapshot = a.e.queue_snapshot();
    let b = snapshot
        .entries
        .iter()
        .find(|e| e.track.id == track("b").id)
        .unwrap();
    assert_eq!(
        snapshot.point,
        Some(music_engine::QueuePoint::StopAfter(b.id))
    );
}

#[tokio::test]
async fn a_pin_comes_back_after_a_moment() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["a", "b", "c"]).await;
    let b = a.e.queue_snapshot().entries[1].id;
    a.e.edit_queue(|q| q.pin(None, b, true)).unwrap();
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    assert!(
        a.e.queue_snapshot()
            .entries
            .iter()
            .find(|e| e.track.id == track("b").id)
            .unwrap()
            .pinned
    );
}

#[tokio::test]
async fn a_very_long_queue_comes_back_whole() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    let mut ids = vec!["a"; 501];
    ids.push("tail");
    a.play(&ids).await;
    assert!(a.queue().contains(&"tail".into()));
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    assert!(a.queue().contains(&"tail".into()), "tail lost");
}

#[tokio::test]
async fn songs_before_the_current_one_come_back_when_repeating() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["m1", "m2", "m3"]).await;
    a.e.edit_queue(|q| q.set_repeat(None, music_engine::RepeatMode::All))
        .unwrap();
    a.e.next().await.unwrap();
    a.e.start_moment_from_words("malayalam party")
        .await
        .unwrap();
    a.e.stop_moment().unwrap();
    assert!(
        a.queue().contains(&"m1".to_string()),
        "m1 lost from a repeating queue"
    );
}

#[tokio::test]
async fn songs_added_before_the_first_pick_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["m1", "m2"]).await;
    a.e.start_moment_from_songs(&[]).await.unwrap();
    a.e.enqueue(vec![track("added")]);
    a.play(&["pick"]).await;
    a.e.stop_moment().unwrap();
    let q = a.queue();
    assert!(
        q.contains(&"m2".to_string()) && q.contains(&"added".to_string()),
        "{q:?}"
    );
}

#[tokio::test]
async fn a_linked_track_added_after_a_restart_stays_out_of_taste() {
    // the moment is on, the app restarts, a linked partner is added on advance
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.e.start_moment_from_songs(&[track("p1").id, track("p2").id])
        .await
        .unwrap();
    a.e.edit_queue(|q| q.link(None, track("p2").id, track("partner")))
        .unwrap();
    a.hear().await;
    a.e.pause();
    a.e.edit_queue(|_| Ok(())).unwrap();
    drop(a);
    let a = open(&dir);
    a.e.restore_session();
    a.e.next().await.unwrap();
    assert_eq!(a.playing(), "p2");
    a.e.stop_moment().unwrap();
    a.e.next().await.unwrap();
    assert_eq!(a.playing(), "partner");
    a.hear().await;
    assert_eq!(a.heard(), 0, "partner added in the moment reached history");
}

#[tokio::test]
async fn going_on_with_a_moment_that_ran_out_stays_out_of_taste() {
    // left idle over 4 h, then Next is pressed instead of Play
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["m1", "m2"]).await;
    a.e.start_moment_from_words("malayalam party")
        .await
        .unwrap();
    let mut s: serde_json::Value = a.e.library().setting("moment").unwrap().unwrap();
    s["last_heard"] = (s["last_heard"].as_u64().unwrap() - MOMENT_IDLE_MS).into();
    a.e.library().set_setting("moment", &s).unwrap();
    let last = a.e.queue_snapshot().entries[35].id;
    a.e.play_entry(last, 0).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.e.next().await.unwrap();
    a.hear().await;
    for e in a.e.queue_snapshot().entries.into_iter().rev().take(1) {
        a.e.play_entry(e.id, 0).await.unwrap();
        a.hear().await;
    }
    assert_eq!(
        a.heard(),
        0,
        "radio from the moment's songs reached history"
    );
}

#[tokio::test]
async fn the_queue_comes_back_exactly_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let id = |a: &App, n: &str| {
        let q = a.e.queue_snapshot();
        q.entries.iter().find(|e| e.track == track(n)).unwrap().id
    };
    let was = {
        let a = open(&dir);
        a.play(&["a", "b", "c", "b", "d", "e", "f"]).await;
        a.e.next().await.unwrap();
        a.e.edit_queue(|q| q.set_shuffle(None, ShuffleMode::Tracks, 7))
            .unwrap();
        let (d, e) = (id(&a, "d"), id(&a, "e"));
        a.e.edit_queue(|q| {
            q.set_repeat(None, RepeatMode::All)?;
            q.pin(None, d, true)?;
            q.set_point(None, Some(QueuePoint::LoopTo(e)))
        })
        .unwrap();
        let was = a.e.queue_snapshot();
        a.e.start_moment_from_words("malayalam party")
            .await
            .unwrap();
        let q = a.e.queue_snapshot();
        assert_eq!(
            (q.repeat, q.shuffle, q.point),
            (RepeatMode::Off, ShuffleMode::Off, None),
            "or the moment would never go on"
        );
        // Also when changed in it, and from one moment to the next.
        a.e.edit_queue(|q| q.set_repeat(None, RepeatMode::One))
            .unwrap();
        a.e.start_moment_from_songs(&[track("p").id]).await.unwrap();
        was
    };
    let a = open(&dir);
    a.e.stop_moment().unwrap();
    let q = a.e.queue_snapshot();
    assert_eq!(q.entries[1].track, track("p"), "finishes first");
    // It was at `b`, which plays next, and then the moment's song is gone.
    a.e.next().await.unwrap();
    let q = a.e.queue_snapshot();
    assert_eq!(q.entries, was.entries);
    assert_eq!(
        (q.current, q.point, q.repeat, q.shuffle),
        (was.current, was.point, was.repeat, was.shuffle)
    );
    a.e.edit_queue(|q| q.set_shuffle(None, ShuffleMode::Off, 0))
        .unwrap();
    assert_eq!(a.queue(), ["a", "b", "c", "b", "d", "e", "f"]);
}

#[tokio::test]
async fn repeating_one_song_waits_for_the_moments_songs() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    a.e.edit_queue(|q| q.set_repeat(None, RepeatMode::One))
        .unwrap();
    a.e.start_moment_from_songs(&[track("p1").id, track("p2").id])
        .await
        .unwrap();
    a.e.stop_moment().unwrap();
    for now in ["p1", "p2", "mine1", "mine1"] {
        assert_eq!(a.playing(), now);
        let entry = a.e.queue_snapshot().current.unwrap();
        a.e.on_player_event(PlayerEvent::Ended { entry })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_stop_after_the_song_that_plays_on_still_holds() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    let at = a.e.queue_snapshot().current.unwrap();
    a.e.edit_queue(|q| q.set_point(None, Some(QueuePoint::StopAfter(at))))
        .unwrap();
    a.e.start_moment_from_songs(&[track("mine1").id])
        .await
        .unwrap();
    a.e.stop_moment().unwrap();
    assert_eq!(a.queue(), ["mine1", "mine2"]);
    let q = a.e.queue_snapshot();
    assert_eq!(q.point, Some(QueuePoint::StopAfter(q.current.unwrap())));
}

/// Makes writing the setting `key` fail, or work again.
fn break_setting(dir: &tempfile::TempDir, key: Option<&str>) {
    let db = rusqlite::Connection::open(dir.path().join("data/library.db")).unwrap();
    for on in ["INSERT", "UPDATE"] {
        let sql = match key {
            Some(k) => format!(
                "CREATE TRIGGER no_{on} BEFORE {on} ON settings WHEN NEW.key = '{k}'
                 BEGIN SELECT RAISE(ABORT, 'disk full'); END"
            ),
            None => format!("DROP TRIGGER no_{on}"),
        };
        db.execute(&sql, []).unwrap();
    }
}

#[tokio::test]
async fn a_moment_that_cannot_be_stored_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["mine1", "mine2"]).await;
    let was = a.e.queue_snapshot();
    for key in ["moment.before", "moment"] {
        break_setting(&dir, Some(key));
        assert!(a.e.start_moment_from_words("party").await.is_err());
        let picks = [track("p").id];
        assert!(a.e.start_moment_from_songs(&picks).await.is_err());
        break_setting(&dir, None);
        assert!(a.e.moment().is_none());
        assert_eq!(a.e.queue_snapshot(), was);
    }
    // The first pick is refused in the same way, and can be tried again.
    a.e.start_moment_from_songs(&[]).await.unwrap();
    break_setting(&dir, Some("moment.before"));
    assert!(a.e.play_tracks(&[track("p").id], 0).await.is_err());
    break_setting(&dir, None);
    assert_eq!(a.queue(), ["mine1", "mine2"]);
    a.play(&["p"]).await;
    a.e.stop_moment().unwrap();
    assert_eq!(a.queue(), ["p", "mine1", "mine2"]);
}

#[tokio::test]
async fn closing_the_app_halfway_through_a_change_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let set = |a: &App, k: &str, v: &serde_json::Value| a.e.library().set_setting(k, v).unwrap();
    let get = |a: &App, k: &str| -> serde_json::Value {
        a.e.library().setting(k).unwrap().unwrap_or_default()
    };
    let own = ["mine1", "mine2"];
    let (session, before, moment) = {
        let a = open(&dir);
        a.play(&own).await;
        a.e.enqueue(vec![]);
        let session = get(&a, "session.v1");
        a.e.start_moment_from_songs(&[track("p").id]).await.unwrap();
        (session, get(&a, "moment.before"), get(&a, "moment"))
    };
    {
        // Ended, but the queue wasn't given back yet.
        let a = open(&dir);
        set(&a, "moment", &serde_json::Value::Null);
    }
    {
        let a = open(&dir);
        assert_eq!(a.queue(), ["p", "mine1", "mine2"]);
        assert!(get(&a, "moment.before").is_null());
        // Given back, but still stored.
        set(&a, "moment.before", &before);
    }
    {
        let a = open(&dir);
        assert_eq!(a.queue(), ["p", "mine1", "mine2"], "not twice");
        // Started, but its queue wasn't stored yet.
        set(&a, "session.v1", &session);
        set(&a, "moment.before", &before);
        set(&a, "moment", &moment);
    }
    {
        let a = open(&dir);
        a.e.stop_moment().unwrap();
        assert_eq!(a.queue(), own);
        // The own queue was stored, and then nothing started.
        set(&a, "moment.before", &before);
    }
    let a = open(&dir);
    assert_eq!(a.queue(), own);
    assert!(get(&a, "moment.before").is_null());
}

#[tokio::test]
async fn radio_after_a_moment_goes_by_the_listeners_own_songs() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.e.edit_queue(|q| q.set_end_behaviour(None, EndBehaviour::Radio))
        .unwrap();
    a.play(&["mine"]).await;
    a.e.start_moment_from_songs(&[track("p").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    until("radio", || a.queue().contains(&"mine-like".into())).await;
    assert!(!a.queue().contains(&"p-like".into()));
    let q = a.e.queue_snapshot().entries;
    let marked: Vec<_> = q.iter().filter(|e| e.in_moment).collect();
    assert_eq!(marked.len(), 1, "only the pick is the moment's");
}

#[tokio::test]
async fn a_dislike_counts_only_in_its_moment() {
    let dir = tempfile::tempdir().unwrap();
    {
        let a = open(&dir);
        a.play(&["mine"]).await;
        a.e.library().like(&track("common0")).unwrap();
        a.e.start_moment_from_songs(&[track("p").id]).await.unwrap();
        until("similar songs", || a.queue().contains(&"common0".into())).await;
        a.e.dislike(&track("common0").id).await.unwrap();
        a.e.dislike(&track("common1").id).await.unwrap();
        assert!(!a.queue().contains(&"common0".into()));
    }
    let a = open(&dir);
    a.play(&["p2"]).await;
    until("similar songs", || a.queue().contains(&"common2".into())).await;
    assert!(!a.queue().contains(&"common0".into()), "after a restart");
    assert_eq!(a.e.disliked().unwrap().len(), 2, "shown as disliked");
    a.e.undislike(&track("common1").id).unwrap();
    assert_eq!(a.e.disliked().unwrap(), [track("common0").id]);
    assert!(a.e.library().disliked().unwrap().is_empty());
    let liked = a.e.library().is_liked(&track("common0").id).unwrap();
    assert!(liked, "a like stays for good");

    a.e.start_moment_from_songs(&[track("p").id]).await.unwrap();
    until("similar songs", || a.queue().contains(&"common0".into())).await;
    assert!(a.e.disliked().unwrap().is_empty(), "another moment");
    a.e.stop_moment().unwrap();
    a.e.dislike(&track("common0").id).await.unwrap();
    assert_eq!(a.e.library().disliked().unwrap(), [track("common0").id]);
}

/// The queue the listener left, whatever moments come in between.
#[derive(Debug, PartialEq)]
struct Own {
    entries: Vec<music_engine::QueueEntry>,
    point: Option<QueuePoint>,
    links: usize,
}

fn own(a: &App) -> Own {
    let q = a.e.queue_snapshot();
    Own {
        entries: q.entries.into_iter().filter(|e| !e.in_moment).collect(),
        point: q.point,
        links: q.links.len(),
    }
}

/// Moments in a row, from the song that is playing and from others, each ended while its
/// first song plays, with and without a restart after every step.
#[tokio::test]
async fn moments_in_a_row_leave_the_listeners_queue_alone() {
    type Point = fn(QueueEntryId) -> QueuePoint;
    let points: [Option<Point>; 3] = [None, Some(QueuePoint::StopAfter), Some(QueuePoint::LoopTo)];
    for restart in [false, true] {
        for picks in [
            &["a", "x"][..],
            &["a", "a"],
            &["x", "a"],
            &["a", "x", "a"],
            &["a", "a", "a"],
            &["x", "y", "a"],
        ] {
            for point in points {
                // On the shared song, and on the same song further on.
                for on in [0, 3] {
                    let case = format!("{picks:?}, {:?} on {on}, {restart}", {
                        point.map(|p| p(QueueEntryId(0)))
                    });
                    let dir = tempfile::tempdir().unwrap();
                    let mut a = open(&dir);
                    a.play(&["a", "b", "a", "c"]).await;
                    let link =
                        |q: &mut music_engine::Queue| q.link(None, track("a").id, track("partner"));
                    a.e.edit_queue(link).unwrap();
                    assert_eq!(a.queue(), ["a", "partner", "b", "a", "c"]);
                    a.e.edit_queue(|q| {
                        let e = q.snapshot().entries[on].id;
                        q.pin(None, e, true)?;
                        q.set_point(None, point.map(|p| p(e)))
                    })
                    .unwrap();
                    let was = own(&a);
                    for pick in picks {
                        a.e.start_moment_from_songs(&[track(pick).id])
                            .await
                            .unwrap();
                        if restart {
                            drop(a);
                            a = open(&dir);
                        }
                        assert_eq!(a.playing(), *pick, "{case}");
                        a.e.stop_moment().unwrap();
                        assert_eq!(own(&a), was, "{case}");
                        if restart {
                            drop(a);
                            a = open(&dir);
                        }
                        assert_eq!(a.playing(), *pick, "{case}");
                        assert_eq!(own(&a), was, "{case}");
                    }
                    a.hear().await;
                    assert_eq!(a.heard(), 0, "{case}: still the moment's play");
                }
            }
        }
    }
}

#[tokio::test]
async fn only_the_shared_play_stays_out_of_history() {
    let ended = async |a: &App| {
        let entry = a.e.queue_snapshot().current.unwrap();
        a.e.on_player_event(PlayerEvent::Ended { entry })
            .await
            .unwrap();
    };
    let shared = async |a: &App| {
        a.play(&["a", "b"]).await;
        a.e.start_moment_from_songs(&[track("a").id]).await.unwrap();
        a.e.stop_moment().unwrap();
        a.hear().await;
        assert_eq!(a.heard(), 0);
        let home = a.e.home().await.shelves;
        assert!(home.iter().all(|s| s.id != "me:recent"));
    };
    // It repeats.
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    shared(&a).await;
    a.e.edit_queue(|q| q.set_repeat(None, RepeatMode::One))
        .unwrap();
    ended(&a).await;
    assert_eq!(a.playing(), "a");
    a.hear().await;
    assert_eq!(a.heard(), 1);

    // The listener goes back to it.
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    shared(&a).await;
    a.e.next().await.unwrap();
    a.e.previous().await.unwrap();
    assert_eq!(a.playing(), "a");
    a.hear().await;
    assert_eq!(a.heard(), 1);

    // They tap it while it plays.
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    shared(&a).await;
    let entry = a.e.queue_snapshot().current.unwrap();
    a.e.play_entry(entry, 0).await.unwrap();
    a.hear().await;
    assert_eq!(a.heard(), 1);

    // Another moment interrupts it, and it plays again after that.
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    shared(&a).await;
    a.e.start_moment_from_songs(&[track("x").id]).await.unwrap();
    a.e.stop_moment().unwrap();
    ended(&a).await;
    assert_eq!(a.playing(), "a");
    a.hear().await;
    assert_eq!(a.heard(), 1);

    // After a restart in the middle, it is still the same play.
    let dir = tempfile::tempdir().unwrap();
    {
        let a = open(&dir);
        a.play(&["a", "b"]).await;
        a.e.start_moment_from_songs(&[track("a").id]).await.unwrap();
        a.e.stop_moment().unwrap();
    }
    let mut a = open(&dir);
    a.e.resume();
    until("it plays", || a.loads() == 1).await;
    a.hear().await;
    assert_eq!(a.heard(), 0);
}

#[tokio::test]
async fn switching_to_a_moment_without_songs_keeps_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let a = open(&dir);
    a.play(&["old", "old2"]).await;
    a.e.start_moment_from_songs(&[track("m1").id])
        .await
        .unwrap();
    a.e.start_moment_from_songs(&[]).await.unwrap();
    a.e.stop_moment().unwrap();
    assert!(a.queue().contains(&"old2".into()), "got {:?}", a.queue());
}
