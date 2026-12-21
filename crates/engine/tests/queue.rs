//! Queue rules from design v2.1 and the UI contract, one test per rule.
#![allow(clippy::unwrap_used)]

use music_core::{AlbumRef, Error, PlaylistId, QueueEntryId, Track, TrackId};
use music_engine::{
    Advance, EndBehaviour, EntryOrigin, Queue, Reason, RepeatMode, ShuffleMode, Trigger,
};

fn track(n: &str) -> Track {
    Track {
        id: format!("test:{n}").parse::<TrackId>().unwrap(),
        title: n.into(),
        artists: vec![],
        album: None,
        duration_ms: Some(180_000),
        track_number: None,
        disc_number: None,
        year: None,
        isrc: None,
        artwork: vec![],
        bpm: None,
        loudness_db: None,
        explicit: false,
    }
}

fn on_album(n: &str, album: &str) -> Track {
    Track {
        album: Some(AlbumRef {
            id: Some(format!("test:{album}").parse().unwrap()),
            title: album.into(),
        }),
        ..track(n)
    }
}

fn reason() -> Reason {
    Reason {
        code: "radio".into(),
        text: "Because you played this".into(),
        source: "ytmusic_radio".into(),
        algorithm_version: 1,
    }
}

fn titles(q: &Queue) -> Vec<String> {
    q.snapshot()
        .entries
        .into_iter()
        .map(|e| e.track.title)
        .collect()
}

fn current(q: &Queue) -> String {
    q.current().unwrap().track.title.clone()
}

fn queue_of(names: &[&str]) -> (Queue, Vec<QueueEntryId>) {
    let mut q = Queue::default();
    let ids = q.append(names.iter().map(|n| track(n)).collect());
    (q, ids)
}

fn play_through(q: &mut Queue) -> Vec<String> {
    let mut played = vec![current(q)];
    for _ in 0..50 {
        match q.advance(Trigger::Ended) {
            Advance::Play(_) => played.push(current(q)),
            _ => break,
        }
    }
    played
}

// ---- revisions -------------------------------------------------------------

#[test]
fn stale_revision_is_rejected_and_nothing_changes() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    let rev = q.revision();
    q.move_entry(Some(rev), ids[2], 1).unwrap();
    let err = q.remove(Some(rev), ids[1]).unwrap_err();
    assert_eq!(err, Error::StaleRevision { current: rev + 1 });
    assert_eq!(titles(&q), ["a", "c", "b"]);
}

#[test]
fn move_target_is_the_final_index() {
    let (mut q, ids) = queue_of(&["a", "b", "c", "d"]);
    q.move_entry(None, ids[0], 3).unwrap();
    assert_eq!(titles(&q), ["b", "c", "d", "a"]);
    q.move_entry(None, ids[0], 1).unwrap();
    assert_eq!(titles(&q), ["b", "a", "c", "d"]);
}

#[test]
fn removing_the_current_entry_moves_to_the_next() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.remove(None, ids[0]).unwrap();
    assert_eq!(current(&q), "b");
}

#[test]
fn duplicates_have_distinct_entries() {
    let (mut q, ids) = queue_of(&["a", "a"]);
    assert_ne!(ids[0], ids[1]);
    q.remove(None, ids[0]).unwrap();
    assert_eq!(titles(&q), ["a"]);
    assert_eq!(q.current().unwrap().id, ids[1]);
}

// ---- manual priority ----------------------------------------------------------

#[test]
fn manual_additions_go_ahead_of_radio() {
    let (mut q, _) = queue_of(&["a"]);
    q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
    q.refresh_radio(
        q.revision(),
        vec![(track("r1"), reason()), (track("r2"), reason())],
        |_| false,
    )
    .unwrap();
    q.add_to_queue(None, vec![track("m")]).unwrap();
    assert_eq!(titles(&q), ["a", "m", "r1", "r2"]);
    let radio = &q.snapshot().entries[2];
    assert_eq!(radio.origin, EntryOrigin::Radio);
    assert_eq!(radio.reason.as_ref().unwrap().source, "ytmusic_radio");
}

#[test]
fn play_next_goes_right_after_current() {
    let (mut q, _) = queue_of(&["a", "b"]);
    q.play_next(None, track("x")).unwrap();
    assert_eq!(titles(&q), ["a", "x", "b"]);
}

// ---- linked tracks -----------------------------------------------------------

#[test]
fn linked_track_follows_and_play_next_goes_first() {
    // If A links to B and you pick Play Next on C, C plays next and B stays pending.
    let (mut q, ids) = queue_of(&["z", "a", "d"]);
    q.link(None, track("a").id, track("b")).unwrap();
    q.set_current(ids[1]).unwrap();
    assert_eq!(titles(&q), ["z", "a", "b", "d"]);
    q.play_next(None, track("c")).unwrap();
    assert_eq!(play_through(&mut q), ["a", "c", "b", "d"]);
}

#[test]
fn link_applies_when_the_current_track_is_already_playing() {
    let (mut q, _) = queue_of(&["a", "d"]);
    q.link(None, track("a").id, track("b")).unwrap();
    assert_eq!(titles(&q), ["a", "b", "d"]);
    assert_eq!(q.snapshot().entries[1].origin, EntryOrigin::Linked);
}

#[test]
fn link_cycles_are_rejected() {
    let (mut q, _) = queue_of(&["x"]);
    q.link(None, track("a").id, track("b")).unwrap();
    q.link(None, track("b").id, track("c")).unwrap();
    assert_eq!(
        q.link(None, track("c").id, track("a")),
        Err(Error::CycleRejected)
    );
    assert_eq!(
        q.link(None, track("d").id, track("d")),
        Err(Error::CycleRejected)
    );
}

#[test]
fn chained_links_play_in_order() {
    let (mut q, _) = queue_of(&["a"]);
    q.link(None, track("a").id, track("b")).unwrap();
    q.link(None, track("b").id, track("c")).unwrap();
    assert_eq!(play_through(&mut q), ["a", "b", "c"]);
}

#[test]
fn a_missing_linked_track_is_skipped_by_removal() {
    // B turns out unavailable: the engine removes it and playback continues.
    let (mut q, _) = queue_of(&["a", "d"]);
    q.link(None, track("a").id, track("b")).unwrap();
    let b = q.snapshot().entries[1].id;
    q.advance(Trigger::Ended);
    q.remove(None, b).unwrap();
    assert_eq!(current(&q), "d");
}

// ---- repeat ------------------------------------------------------------------

#[test]
fn repeat_count_plays_the_track_n_times_then_moves_on() {
    let (mut q, _) = queue_of(&["a", "b"]);
    q.set_repeat(None, RepeatMode::Count(3)).unwrap();
    assert_eq!(play_through(&mut q), ["a", "a", "a", "b", "b", "b"]);
    assert!(q.set_repeat(None, RepeatMode::Count(0)).is_err());
}

#[test]
fn skip_ignores_repeat_one() {
    let (mut q, _) = queue_of(&["a", "b"]);
    q.set_repeat(None, RepeatMode::One).unwrap();
    assert!(matches!(q.advance(Trigger::Ended), Advance::Play(_)));
    assert_eq!(current(&q), "a");
    q.advance(Trigger::Skip);
    assert_eq!(current(&q), "b");
}

#[test]
fn repeat_all_wraps() {
    let (mut q, ids) = queue_of(&["a", "b"]);
    q.set_repeat(None, RepeatMode::All).unwrap();
    q.set_current(ids[1]).unwrap();
    assert_eq!(q.advance(Trigger::Ended), Advance::Play(ids[0]));
}

// ---- shuffle -----------------------------------------------------------------

#[test]
fn shuffle_keeps_current_and_off_restores_with_additions() {
    let (mut q, ids) = queue_of(
        &(0..20)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    q.set_current(ids[3]).unwrap();
    let before = titles(&q);
    q.set_shuffle(None, ShuffleMode::Tracks, 42).unwrap();
    let shuffled = titles(&q);
    assert_eq!(shuffled[..4], before[..4]);
    assert_ne!(shuffled, before);
    q.add_to_queue(None, vec![track("late")]).unwrap();
    q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    let mut expect = before.clone();
    expect.push("late".into());
    assert_eq!(titles(&q), expect);
    assert_eq!(q.current().unwrap().id, ids[3]);
}

#[test]
fn album_shuffle_keeps_each_album_in_order_and_restores() {
    let mut q = Queue::default();
    q.append(vec![track("now")]);
    for album in ["x", "y", "z", "w"] {
        q.append(
            (1..=3)
                .map(|n| on_album(&format!("{album}{n}"), album))
                .collect(),
        );
    }
    let before = titles(&q);
    q.set_shuffle(None, ShuffleMode::Albums, 7).unwrap();
    let after = titles(&q);
    assert_ne!(after, before);
    assert_eq!(after[0], "now");
    for album in ["x", "y", "z", "w"] {
        let pos: Vec<usize> = (1..=3)
            .map(|n| {
                after
                    .iter()
                    .position(|t| *t == format!("{album}{n}"))
                    .unwrap()
            })
            .collect();
        assert_eq!(
            pos,
            [pos[0], pos[0] + 1, pos[0] + 2],
            "album {album} stays together and in order"
        );
    }
    q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    assert_eq!(titles(&q), before, "shuffled albums restored");
}

#[test]
fn shuffle_is_deterministic_per_seed() {
    let names: Vec<String> = (0..10).map(|i| i.to_string()).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut a, _) = queue_of(&refs);
    let (mut b, _) = queue_of(&refs);
    a.set_shuffle(None, ShuffleMode::Tracks, 99).unwrap();
    b.set_shuffle(None, ShuffleMode::Tracks, 99).unwrap();
    assert_eq!(titles(&a), titles(&b));
}

// ---- radio -------------------------------------------------------------------

#[test]
fn radio_refresh_keeps_manual_pinned_and_committed_next() {
    let (mut q, _) = queue_of(&["a"]);
    q.refresh_radio(
        q.revision(),
        vec![
            (track("r1"), reason()),
            (track("r2"), reason()),
            (track("r3"), reason()),
        ],
        |_| false,
    )
    .unwrap();
    let r3 = q.snapshot().entries[3].id;
    q.pin(None, r3, true).unwrap();
    q.add_to_queue(None, vec![track("m")]).unwrap();
    // Now: a, m, r1, r2, r3(pinned). The committed next is m (manual).
    q.refresh_radio(q.revision(), vec![(track("n1"), reason())], |_| false)
        .unwrap();
    assert_eq!(titles(&q), ["a", "m", "r3", "n1"]);
}

#[test]
fn radio_refresh_keeps_a_committed_radio_next_unless_blocked() {
    let (mut q, _) = queue_of(&["a"]);
    q.refresh_radio(
        q.revision(),
        vec![(track("r1"), reason()), (track("r2"), reason())],
        |_| false,
    )
    .unwrap();
    q.refresh_radio(q.revision(), vec![(track("n1"), reason())], |_| false)
        .unwrap();
    assert_eq!(titles(&q), ["a", "r1", "n1"], "committed next kept");
    q.refresh_radio(
        q.revision(),
        vec![(track("n2"), reason()), (track("bad"), reason())],
        |t| t.title == "r1" || t.title == "bad",
    )
    .unwrap();
    assert_eq!(
        titles(&q),
        ["a", "n2"],
        "blocked next replaced, blocked tracks not added"
    );
}

#[test]
fn radio_refresh_never_runs_during_a_drag_or_on_a_stale_revision() {
    let (mut q, _) = queue_of(&["a"]);
    q.set_dragging(true);
    assert!(
        q.refresh_radio(q.revision(), vec![(track("r"), reason())], |_| false)
            .is_err()
    );
    q.set_dragging(false);
    let stale = q.revision();
    q.add_to_queue(None, vec![track("m")]).unwrap();
    assert!(matches!(
        q.refresh_radio(stale, vec![(track("r"), reason())], |_| false),
        Err(Error::StaleRevision { .. })
    ));
    assert_eq!(titles(&q), ["a", "m"]);
}

#[test]
fn clear_autoplay_keeps_manual_and_pinned() {
    let (mut q, _) = queue_of(&["a", "m"]);
    q.refresh_radio(
        q.revision(),
        vec![(track("r1"), reason()), (track("r2"), reason())],
        |_| false,
    )
    .unwrap();
    let r2 = q.snapshot().entries[3].id;
    q.pin(None, r2, true).unwrap();
    q.clear_autoplay(None).unwrap();
    assert_eq!(titles(&q), ["a", "m", "r2"]);
}

// ---- end of queue -----------------------------------------------------------

#[test]
fn end_behaviours() {
    let (mut q, _) = queue_of(&["a"]);
    assert_eq!(q.advance(Trigger::Ended), Advance::Stop);

    let (mut q, _) = queue_of(&["a"]);
    q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
    assert_eq!(q.advance(Trigger::Ended), Advance::NeedRadio);
    q.refresh_radio(q.revision(), vec![(track("r"), reason())], |_| false)
        .unwrap();
    assert!(matches!(q.advance(Trigger::Ended), Advance::Play(_)));
    assert_eq!(current(&q), "r");
}

#[test]
fn fallback_plays_once_and_a_self_referencing_fallback_stops() {
    let p: PlaylistId = "test:evening".parse().unwrap();
    let (mut q, _) = queue_of(&["a"]);
    q.set_end_behaviour(None, EndBehaviour::Fallback(p.clone()))
        .unwrap();
    assert_eq!(q.advance(Trigger::Ended), Advance::NeedFallback(p));
    q.append_fallback(vec![track("f1"), track("f2")]);
    assert!(matches!(q.advance(Trigger::Ended), Advance::Play(_)));
    assert!(matches!(q.advance(Trigger::Ended), Advance::Play(_)));
    assert_eq!(current(&q), "f2");
    assert_eq!(q.advance(Trigger::Ended), Advance::Stop, "no endless loop");
}

#[test]
fn a_stop_timer_overrides_autoplay() {
    let (mut q, _) = queue_of(&["a"]);
    q.set_end_behaviour(None, EndBehaviour::Radio).unwrap();
    q.set_autoplay_blocked(true);
    assert_eq!(q.advance(Trigger::Ended), Advance::Stop);
}

// ---- play temporarily and persistence ---------------------------------------

#[test]
fn play_temporarily_restores_the_previous_queue_and_position() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.set_current(ids[1]).unwrap();
    q.play_temporarily(vec![track("t1"), track("t2")], 42_000)
        .unwrap();
    assert!(q.snapshot().temporary);
    assert_eq!(titles(&q), ["t1", "t2"]);
    q.advance(Trigger::Ended);
    let restored = q.advance(Trigger::Ended);
    assert_eq!(
        restored,
        Advance::RestorePrevious {
            entry: Some(ids[1]),
            position_ms: 42_000
        }
    );
    assert_eq!(titles(&q), ["a", "b", "c"]);
    assert!(!q.snapshot().temporary);
    // Entry IDs stay unique after restoring.
    let added = q.append(vec![track("d")]);
    assert!(added[0] > QueueEntryId(5));
}

#[test]
fn queue_survives_a_restart() {
    let (mut q, ids) = queue_of(&["a", "b", "c"]);
    q.set_current(ids[1]).unwrap();
    q.set_repeat(None, RepeatMode::Count(2)).unwrap();
    q.set_shuffle(None, ShuffleMode::Tracks, 3).unwrap();
    q.link(None, track("c").id, track("d")).unwrap();
    let saved = serde_json::to_string(&q).unwrap();

    let mut back: Queue = serde_json::from_str(&saved).unwrap();
    assert_eq!(back.snapshot(), q.snapshot());
    back.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    assert_eq!(titles(&back), ["a", "b", "c"]);
}
