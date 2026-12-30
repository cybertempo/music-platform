//! Moving and removing several songs of the queue at once, groups, and undo.
#![allow(clippy::unwrap_used)]
use music_core::*;
use music_engine::{
    Advance, EntryOrigin, Queue, QueuePoint, Reason, RepeatMode, ShuffleMode, Trigger,
};

fn track(n: &str) -> Track {
    serde_json::from_value(serde_json::json!({
        "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
        "duration_ms": null, "track_number": null, "disc_number": null, "year": null,
        "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
    }))
    .unwrap()
}

/// One song per letter, the first one current.
fn queue_of(names: &str) -> Queue {
    let mut q = Queue::default();
    q.append(names.chars().map(|c| track(&c.to_string())).collect());
    q
}

fn id(q: &Queue, name: char) -> QueueEntryId {
    let s = q.snapshot();
    let e = s.entries.iter().find(|e| e.track.title == name.to_string());
    e.unwrap().id
}

fn ids(q: &Queue, names: &str) -> Vec<QueueEntryId> {
    names.chars().map(|c| id(q, c)).collect()
}

/// The queue in short: groups in brackets, `*` before the current song.
fn show(q: &Queue) -> String {
    let s = q.snapshot();
    let mut out = String::new();
    for e in &s.entries {
        let group = s.groups.iter().find(|g| g.entries.contains(&e.id));
        if group.is_some_and(|g| g.entries[0] == e.id) {
            out.push('[');
        }
        if s.current == Some(e.id) {
            out.push('*');
        }
        out.push_str(&e.track.title);
        if group.is_some_and(|g| g.entries.last() == Some(&e.id)) {
            out.push(']');
        }
    }
    out
}

fn moved(q: &mut Queue, names: &str, to: usize) {
    let e = ids(q, names);
    q.move_entries(Some(q.revision()), &e, to).unwrap();
}

fn group(q: &mut Queue, names: &str) -> u64 {
    let e = ids(q, names);
    q.group_entries(Some(q.revision()), &e).unwrap()
}

fn play(q: &mut Queue, name: char) {
    q.set_current(id(q, name)).unwrap();
}

#[test]
fn songs_land_together_in_the_order_given() {
    let mut q = queue_of("abcdef");
    moved(&mut q, "eb", 1);
    assert_eq!(show(&q), "*aebcdf");
    moved(&mut q, "cf", 99);
    assert_eq!(show(&q), "*aebdcf");
    // The current song keeps playing wherever it goes.
    moved(&mut q, "da", 2);
    assert_eq!(show(&q), "ebd*acf");
}

#[test]
fn a_wrong_edit_changes_nothing() {
    let mut q = queue_of("abc");
    let a = id(&q, 'a');
    let gone = QueueEntryId(99);
    let old = q.revision();
    assert!(q.move_entries(None, &[a, gone], 0).is_err());
    assert!(q.move_entries(None, &[a, a], 0).is_err());
    assert!(q.move_entries(None, &[], 0).is_err());
    assert!(q.remove_entries(None, &[a, gone]).is_err());
    assert!(q.group_entries(None, &[a]).is_err());
    assert!(q.ungroup(None, 7, None).is_err());
    assert!(matches!(
        q.move_entries(Some(old + 1), &[a], 0),
        Err(Error::StaleRevision { .. })
    ));
    assert_eq!((show(&q).as_str(), q.revision()), ("*abc", old));
    assert!(q.undo_edit(None).is_err(), "nothing to undo");
}

#[test]
fn removing_several_goes_on_with_the_next_that_stays() {
    let mut q = queue_of("abcdef");
    play(&mut q, 'c');
    let e = ids(&q, "bcd");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(show(&q), "a*ef");
    let e = ids(&q, "ef");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(show(&q), "a", "it ran out");

    let mut q = queue_of("abcd");
    q.set_repeat(None, RepeatMode::All).unwrap();
    play(&mut q, 'c');
    let e = ids(&q, "cd");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(show(&q), "*ab");
}

#[test]
fn a_group_goes_where_its_first_song_was() {
    let mut q = queue_of("abcdef");
    group(&mut q, "eb");
    assert_eq!(show(&q), "*acd[eb]f");
    // The current song leads, so none is passed over.
    let mut q = queue_of("abcdef");
    play(&mut q, 'c');
    group(&mut q, "ebc");
    assert_eq!(show(&q), "a[*ceb]df");
    // A song that has played joins those to come.
    let mut q = queue_of("abcdef");
    play(&mut q, 'c');
    group(&mut q, "ae");
    assert_eq!(show(&q), "b*cd[ae]f");
}

#[test]
fn ungrouping_puts_songs_back() {
    let mut q = queue_of("abcdef");
    let g = group(&mut q, "ebc");
    assert_eq!(show(&q), "*ad[ebc]f");
    moved(&mut q, "ebc", 1);
    assert_eq!(show(&q), "*a[ebc]df");
    q.ungroup(Some(q.revision()), g, None).unwrap();
    assert_eq!(show(&q), "*abcdef");
}

#[test]
fn ungrouping_never_passes_over_or_repeats_a_song() {
    // Both old neighbours of d have played or are playing, so it stays put.
    let mut q = queue_of("abcdefg");
    let g = group(&mut q, "gd");
    assert_eq!(show(&q), "*abcef[gd]");
    play(&mut q, 'e');
    q.ungroup(None, g, None).unwrap();
    assert_eq!(show(&q), "abc*efgd");
    // The one before it is gone: it goes ahead of the one after it.
    let mut q = queue_of("abcdefg");
    let g = group(&mut q, "gd");
    q.remove(None, id(&q, 'c')).unwrap();
    q.ungroup(None, g, None).unwrap();
    assert_eq!(show(&q), "*abdefg");
    // The playing song and those before it don't move.
    let mut q = queue_of("abcdefg");
    let g = group(&mut q, "gdc");
    assert_eq!(show(&q), "*abef[gdc]");
    play(&mut q, 'd');
    q.ungroup(None, g, None).unwrap();
    assert_eq!(show(&q), "abefg*dc");
}

#[test]
fn songs_in_the_middle_of_a_group_belong_to_it() {
    let mut q = queue_of("abcdef");
    let g = group(&mut q, "bcd");
    moved(&mut q, "f", 2);
    assert_eq!(show(&q), "*a[bfcd]e");
    moved(&mut q, "c", 5);
    assert_eq!(show(&q), "*a[bfd]ec");
    moved(&mut q, "b", 3);
    assert_eq!(show(&q), "*a[fdb]ec", "at its edge it stays");
    play(&mut q, 'f');
    q.play_next(None, track("x")).unwrap();
    assert_eq!(show(&q), "a[*fxdb]ec");
    q.insert_after(None, id(&q, 'b'), vec![track("y")]).unwrap();
    assert_eq!(show(&q), "a[*fxdb]yec");
    q.ungroup(None, g, None).unwrap();
    assert!(q.groups().is_empty());
}

#[test]
fn whole_groups_move_and_songs_change_groups() {
    let mut q = queue_of("abcdefgh");
    group(&mut q, "bc");
    group(&mut q, "efg");
    assert_eq!(show(&q), "*a[bc]d[efg]h");
    moved(&mut q, "efg", 1);
    assert_eq!(show(&q), "*a[efg][bc]dh");
    // Several groups and songs at once.
    moved(&mut q, "hbcd", 1);
    assert_eq!(show(&q), "*ah[bc]d[efg]");
    group(&mut q, "eb");
    assert_eq!(show(&q), "*ahcd[eb][fg]", "one song isn't a group");
    // A group dropped into another becomes part of it.
    moved(&mut q, "eb", 5);
    assert_eq!(show(&q), "*ahcd[febg]");
    let e = ids(&q, "febg");
    q.remove_entries(None, &e[1..]).unwrap();
    assert_eq!(show(&q), "*ahcdf");
}

#[test]
fn songs_can_be_taken_out_of_a_group() {
    let mut q = queue_of("abcdefgh");
    let g = group(&mut q, "gcef");
    assert_eq!(show(&q), "*abd[gcef]h");
    let e = ids(&q, "ce");
    q.ungroup(None, g, Some(&e)).unwrap();
    assert_eq!(show(&q), "*abcde[gf]h");
    let e = ids(&q, "f");
    q.ungroup(None, g, Some(&e)).unwrap();
    assert_eq!(show(&q), "*abcdefgh", "two songs were left, so it ends");

    // The playing one leaves, and those before it, or they would play again.
    let mut q = queue_of("abcdef");
    let g = group(&mut q, "bcde");
    play(&mut q, 'c');
    let e = ids(&q, "c");
    q.ungroup(None, g, Some(&e)).unwrap();
    assert_eq!(show(&q), "ab*c[de]f");
}

#[test]
fn shuffle_keeps_a_group_together() {
    for seed in 0..40 {
        let mut q = queue_of("abcdefghij");
        group(&mut q, "hcf");
        q.set_shuffle(None, ShuffleMode::Tracks, seed).unwrap();
        assert!(show(&q).contains("[hcf]"), "{}", show(&q));
        q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
        assert_eq!(show(&q), "*abdeg[hcf]ij");

        // From the middle of a group, with a stop inside another.
        let mut q = queue_of("abcdefghij");
        group(&mut q, "abc");
        group(&mut q, "fgh");
        play(&mut q, 'b');
        q.set_point(None, Some(QueuePoint::StopAfter(id(&q, 'g'))))
            .unwrap();
        q.set_shuffle(None, ShuffleMode::Tracks, seed).unwrap();
        let s = show(&q);
        assert!(s.starts_with("[a*bc]") && s.contains("[fgh]"), "{s}");

        // Made while shuffled: it holds in the old order, and ungroups into that.
        let mut q = queue_of("abcdefghij");
        q.set_shuffle(None, ShuffleMode::Tracks, seed).unwrap();
        let g = group(&mut q, "icf");
        assert!(show(&q).contains("[icf]"));
        q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
        assert_eq!(show(&q), "*ab[icf]deghj");
        q.ungroup(None, g, None).unwrap();
        assert_eq!(show(&q), "*abcdefghij");
    }
}

#[test]
fn only_the_chosen_songs_are_shuffled() {
    let mut mixed = std::collections::HashSet::new();
    for seed in (1..40_u64).map(|n| n.wrapping_mul(0x9E37_79B9_7F4A_7C15)) {
        let mut q = queue_of("abcdefgh");
        play(&mut q, 'b');
        let e = ids(&q, "hadf");
        q.shuffle_entries(None, &e, seed).unwrap();
        let s = show(&q);
        assert!(
            s.starts_with("a*bc") && s.ends_with("eg") && s != "a*bcdfheg",
            "{s}"
        );
        mixed.insert(s);
        q.undo_edit(None).unwrap();
        assert_eq!(show(&q), "a*bcdefgh");

        // A group stays one, also while it plays; what has played doesn't come again.
        let g = group(&mut q, "defg");
        play(&mut q, 'e');
        let e = q.groups()[0].entries.clone();
        q.shuffle_entries(None, &e, seed).unwrap();
        assert_eq!(show(&q), "abc[d*egf]h");
        assert_eq!(q.groups()[0].id, g);
        // Songs from elsewhere don't join the group they are gathered in.
        let mut q = queue_of("abcdefgh");
        group(&mut q, "bcd");
        let e = ids(&q, "cg");
        q.shuffle_entries(None, &e, seed).unwrap();
        assert_eq!(show(&q), "*a[bd]gcefh");
        assert!(q.shuffle_entries(None, &e[..1], seed).is_err());
    }
    assert_eq!(mixed.len(), 5, "every order but the old one");
}

/// Plays on by itself and returns the songs, up to eight or a stop.
fn heard(q: &mut Queue) -> String {
    let mut out = String::new();
    while out.len() < 8 && matches!(q.advance(Trigger::Ended), Advance::Play(_)) {
        out.push_str(&q.current().unwrap().track.title);
    }
    out
}

#[test]
fn a_group_loops_until_the_listener_goes_past_it() {
    let mut q = queue_of("abcdef");
    let g = group(&mut q, "cd");
    let looping = Some(QueuePoint::LoopGroup(g));
    q.set_point(None, looping).unwrap();
    assert_eq!(heard(&mut q), "bcdcdcdc");
    // It covers what joins, and shuffling and moving it.
    q.insert_after(None, id(&q, 'c'), vec![track("x")]).unwrap();
    assert_eq!(heard(&mut q), "xdcxdcxd");
    let e = q.groups()[0].entries.clone();
    q.move_entries(None, &e, 0).unwrap();
    q.set_shuffle(None, ShuffleMode::Tracks, 3).unwrap();
    q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    assert_eq!(heard(&mut q), "cxdcxdcx");
    // Removing its last song while that plays goes on with its first.
    play(&mut q, 'd');
    q.remove(None, id(&q, 'd')).unwrap();
    assert_eq!(q.current().unwrap().track.title, "c");
    play(&mut q, 'a');
    assert_eq!(q.point(), None, "past the group");

    // Before it, the loop is still to come. Without the group, there is none.
    let mut q = queue_of("abcdef");
    play(&mut q, 'c');
    let g = group(&mut q, "cd");
    q.set_point(None, Some(QueuePoint::LoopGroup(g))).unwrap();
    play(&mut q, 'a');
    assert!(q.point().is_some());
    q.ungroup(None, g, None).unwrap();
    assert_eq!(q.point(), None);
    assert!(q.set_point(None, Some(QueuePoint::LoopGroup(g))).is_err());
}

#[test]
fn the_music_stops_after_a_group() {
    let mut q = queue_of("abcdef");
    let g = group(&mut q, "bcd");
    q.set_point(None, Some(QueuePoint::StopAfterGroup(g)))
        .unwrap();
    moved(&mut q, "d", 1);
    assert_eq!(show(&q), "*a[dbc]ef");
    assert_eq!(q.point_entry(), Some(id(&q, 'c')), "its last song now");
    let e = ids(&q, "bc");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(q.point(), Some(QueuePoint::StopAfter(id(&q, 'd'))));
    q.undo_edit(None).unwrap();
    assert_eq!(q.point(), Some(QueuePoint::StopAfterGroup(g)));
    let e = ids(&q, "dbc");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(q.point(), Some(QueuePoint::StopAfter(id(&q, 'a'))));
    q.undo_edit(None).unwrap();
    assert_eq!(heard(&mut q), "dbc");
    assert_eq!((show(&q).as_str(), q.point()), ("a[dbc]*ef", None));
}

#[test]
fn a_group_can_have_a_name() {
    let mut q = queue_of("abcd");
    let g = group(&mut q, "bc");
    let name = |q: &Queue| q.groups()[0].name.clone();
    assert_eq!(name(&q), None);
    q.rename_group(None, g, "  Road trip ").unwrap();
    assert!(q.rename_group(None, g, &"x".repeat(41)).is_err());
    let e = ids(&q, "bc");
    q.move_entries(None, &e, 0).unwrap();
    q.undo_edit(None).unwrap();
    assert_eq!(name(&q).as_deref(), Some("Road trip"));
    q.rename_group(None, g, " ").unwrap();
    assert_eq!(name(&q), None);
    assert!(q.rename_group(None, g + 9, "x").is_err());
}

#[test]
fn grouped_suggestions_are_the_listeners() {
    let reason = Reason {
        code: "radio".into(),
        text: String::new(),
        source: "fake".into(),
        algorithm_version: 1,
    };
    let mut q = queue_of("ab");
    let picks = |n: &str| -> Vec<_> {
        let t = n.chars().map(|c| track(&c.to_string()));
        t.map(|t| (t, reason.clone())).collect()
    };
    q.append_picks(picks("vwxyz"));
    let g = group(&mut q, "xz");
    q.refresh_radio(q.revision(), picks("pq"), |_| false)
        .unwrap();
    assert_eq!(show(&q), "*ab[xz]pq");
    q.clear_autoplay(None).unwrap();
    assert_eq!(show(&q), "*ab[xz]");
    q.ungroup(None, g, None).unwrap();
    assert!(q.snapshot().entries[2].origin == EntryOrigin::Radio);
    q.clear_autoplay(None).unwrap();
    assert_eq!(show(&q), "*ab", "and suggestions again afterwards");
}

#[test]
fn an_edit_can_be_undone() {
    let mut q = queue_of("abcdefg");
    let g = group(&mut q, "cde");
    q.pin(None, id(&q, 'f'), true).unwrap();
    q.set_point(None, Some(QueuePoint::StopAfter(id(&q, 'd'))))
        .unwrap();
    let before = q.snapshot();
    let same = |q: &Queue| {
        let s = q.snapshot();
        assert_eq!(s.entries, before.entries);
        assert_eq!((s.groups, s.point), (before.groups.clone(), before.point));
        assert!(s.revision > before.revision);
    };
    let e = ids(&q, "adef");
    q.remove_entries(None, &e).unwrap();
    assert_eq!(show(&q), "*bcg", "the point went to the song before");
    q.undo_edit(Some(q.revision())).unwrap();
    let s = q.snapshot();
    assert_eq!(
        (s.entries, &s.groups),
        (before.entries.clone(), &before.groups)
    );
    assert_eq!(show(&q), "a*b[cde]fg", "what plays goes on");
    assert!(q.undo_edit(None).is_err(), "once only");

    moved(&mut q, "dg", 0);
    q.undo_edit(None).unwrap();
    same(&q);
    group(&mut q, "gd");
    q.undo_edit(None).unwrap();
    same(&q);
    q.ungroup(None, g, None).unwrap();
    q.undo_edit(None).unwrap();
    same(&q);

    // What happened meanwhile stays.
    q.remove(None, id(&q, 'f')).unwrap();
    q.add_to_queue(None, vec![track("x")]).unwrap();
    q.undo_edit(None).unwrap();
    assert_eq!(show(&q), "a*b[cde]fgx");
    q.remove(None, id(&q, 'f')).unwrap();
    q.set_shuffle(None, ShuffleMode::Tracks, 1).unwrap();
    assert!(q.undo_edit(None).is_err(), "not into another order");

    // The last song, playing.
    let mut q = queue_of("ab");
    play(&mut q, 'b');
    q.remove(None, id(&q, 'b')).unwrap();
    q.undo_edit(None).unwrap();
    assert_eq!(show(&q), "a*b");
}

#[test]
fn undo_while_shuffled_also_restores_the_real_order() {
    let mut q = queue_of("abcdef");
    q.set_shuffle(None, ShuffleMode::Tracks, 5).unwrap();
    let shuffled = show(&q);
    let e = ids(&q, "ce");
    q.remove_entries(None, &e).unwrap();
    q.undo_edit(None).unwrap();
    assert_eq!(show(&q), shuffled);
    q.set_shuffle(None, ShuffleMode::Off, 0).unwrap();
    assert_eq!(show(&q), "*abcdef");
}

#[test]
fn a_group_is_kept_when_the_app_closes() {
    let mut q = queue_of("abcde");
    let g = group(&mut q, "db");
    let saved = serde_json::to_string(&q).unwrap();
    let mut q: Queue = serde_json::from_str(&saved).unwrap();
    assert_eq!(show(&q), "*ac[db]e");
    q.ungroup(None, g, None).unwrap();
    assert_eq!(show(&q), "*abcde");
}

#[test]
fn random_edits_keep_groups_whole_and_lose_no_song() {
    let mut rng = 0x9E37_79B9_7F4A_7C15_u64;
    let mut pick = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % n.max(1) as u64) as usize
    };
    for _ in 0..400 {
        let mut q = queue_of("abcdefghijkl");
        for step in 0..60 {
            let s = q.snapshot();
            let mut left: Vec<_> = s.entries.iter().map(|e| e.id).collect();
            let len = left.len();
            let some: Vec<_> = (0..(1 + pick(4)).min(len))
                .map(|_| left.swap_remove(pick(left.len())))
                .collect();
            let g = s.groups.get(pick(s.groups.len()));
            let coming = |q: &Queue| -> Vec<_> {
                let s = q.snapshot();
                let at = s.entries.iter().position(|e| Some(e.id) == s.current);
                let from = at.map_or(0, |i| i + 1);
                let mut c: Vec<_> = s.entries[from..].iter().map(|e| e.id).collect();
                c.sort();
                c
            };
            let before = coming(&q);
            let mut expected = Some(len);
            match pick(14) {
                0 if len > 6 => {
                    if q.remove_entries(None, &some).is_ok() {
                        expected = Some(len - some.len());
                    }
                }
                1 | 2 => drop(q.move_entries(None, &some, pick(len + 1))),
                3 | 4 => drop(q.group_entries(None, &some)),
                5 => {
                    if let Some(g) = g {
                        q.ungroup(None, g.id, None).unwrap();
                        assert_eq!(coming(&q), before, "none skipped or repeated");
                    }
                }
                6 => {
                    if let Some(g) = g {
                        let out = &g.entries[pick(g.entries.len())..];
                        q.ungroup(None, g.id, Some(out)).unwrap();
                        assert_eq!(coming(&q), before, "none skipped or repeated");
                    }
                }
                7 => drop(q.set_shuffle(None, ShuffleMode::Tracks, step)),
                8 => drop(q.set_shuffle(None, ShuffleMode::Off, 0)),
                9 => drop(q.set_current(some[0])),
                10 => {
                    if q.undo_edit(None).is_ok() {
                        expected = None;
                    }
                }
                11 => drop(q.shuffle_entries(None, &some, step)),
                12 => {
                    if let Some(g) = g {
                        let p = [
                            QueuePoint::LoopGroup(g.id),
                            QueuePoint::StopAfterGroup(g.id),
                        ];
                        drop(q.set_point(None, Some(p[pick(2)])));
                    }
                }
                _ => {
                    assert!(q.insert_after(None, some[0], vec![track("n")]).is_ok());
                    expected = Some(len + 1);
                }
            }
            let s = q.snapshot();
            if s.point.is_some() {
                let at = q
                    .point_entry()
                    .and_then(|p| s.entries.iter().position(|e| e.id == p));
                let now = s.entries.iter().position(|e| Some(e.id) == s.current);
                assert!(at.is_some() && at >= now, "the point is still to come");
            }
            if let Some(n) = expected {
                assert_eq!(s.entries.len(), n);
            }
            let mut unique: Vec<_> = s.entries.iter().map(|e| e.id).collect();
            for g in &s.groups {
                assert!(g.entries.len() > 1);
                let at = unique.iter().position(|e| *e == g.entries[0]).unwrap();
                assert_eq!(unique[at..at + g.entries.len()], g.entries[..]);
            }
            let grouped = s.groups.iter().map(|g| g.entries.len()).sum::<usize>();
            assert_eq!(s.entries.iter().filter(|e| e.grouped).count(), grouped);
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), s.entries.len());
            assert!(s.current.is_none_or(|c| unique.contains(&c)));
        }
        q.set_point(None, None).unwrap();
        while matches!(q.advance(Trigger::Skip), Advance::Play(_)) {}
    }
}
