//! Several songs at once: moving and removing them, and groups that stay together.
//!
//! A group is always one unbroken run in the queue. [`Queue::tidy_groups`] keeps that true
//! after every edit: what ends up between two songs of a group belongs to it.

use std::collections::{HashMap, HashSet};

use music_core::{Error, QueueEntryId, Result, Track};
use serde::{Deserialize, Serialize};

use super::{EntryOrigin, Queue, QueueEntry, QueuePoint};
use crate::playlist_edit::GroupSongs;

/// Longest name of a group, in characters.
pub const MAX_GROUP_NAME: usize = 40;

/// Songs that stay together, in queue order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueGroup {
    pub id: u64,
    pub entries: Vec<QueueEntryId>,
    #[serde(default)]
    pub name: Option<String>,
    /// Where its songs came from, in the order they were in then.
    homes: Vec<Home>,
    /// Those places are in the shuffled order.
    while_shuffled: bool,
}

/// The old neighbours of a grouped song.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Home {
    entry: QueueEntryId,
    /// The entry before it, which can be of the same group.
    after: Option<QueueEntryId>,
    /// The next entry that isn't of the group.
    before: Option<QueueEntryId>,
}

/// What it takes to undo the last edit.
#[derive(Debug, Clone)]
pub(crate) struct Undo {
    order: Vec<QueueEntryId>,
    original: Option<Vec<QueueEntryId>>,
    removed: Vec<QueueEntry>,
    current: Option<QueueEntryId>,
    point: Option<QueuePoint>,
    groups: Vec<QueueGroup>,
}

impl QueueGroup {
    /// The same group where its entries have other IDs.
    pub(crate) fn renamed(&self, ids: &HashMap<QueueEntryId, QueueEntryId>) -> Self {
        let new = |e: &QueueEntryId| ids.get(e).copied().unwrap_or(*e);
        Self {
            entries: self.entries.iter().map(new).collect(),
            homes: (self.homes.iter())
                .map(|h| Home {
                    entry: new(&h.entry),
                    after: h.after.as_ref().map(new),
                    before: h.before.as_ref().map(new),
                })
                .collect(),
            ..self.clone()
        }
    }
}

fn homes(order: &[QueueEntryId], group: &HashSet<QueueEntryId>) -> Vec<Home> {
    let mut out = Vec::with_capacity(group.len());
    let mut before = None;
    for (i, e) in order.iter().enumerate().rev() {
        if group.contains(e) {
            let after = i.checked_sub(1).map(|p| order[p]);
            out.push(Home {
                entry: *e,
                after,
                before,
            });
        } else {
            before = Some(*e);
        }
    }
    out.reverse();
    out
}

/// `old` without what is gone, and with what `now` has besides it right after the entry
/// it follows there.
fn merged(old: &[QueueEntryId], now: &[QueueEntryId]) -> Vec<QueueEntryId> {
    let known: HashSet<_> = old.iter().copied().collect();
    let mut added: HashMap<Option<QueueEntryId>, Vec<QueueEntryId>> = HashMap::new();
    let mut last = None;
    for e in now {
        if known.contains(e) {
            last = Some(*e);
        } else {
            added.entry(last).or_default().push(*e);
        }
    }
    let mut out = added.remove(&None).unwrap_or_default();
    for e in old {
        out.push(*e);
        out.append(&mut added.remove(&Some(*e)).unwrap_or_default());
    }
    out
}

impl Queue {
    pub fn groups(&self) -> &[QueueGroup] {
        &self.groups
    }

    pub(super) fn group(&self, id: u64) -> Option<&QueueGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    // ---- playlists -------------------------------------------------------------------

    /// The songs of a playlist, to be edited like a queue. Nothing in it is current.
    pub(crate) fn arranged(
        songs: Vec<(QueueEntryId, Track)>,
        groups: Vec<QueueGroup>,
        last_group: u64,
    ) -> Self {
        let mut q = Self {
            groups,
            next_link_id: last_group,
            ..Self::default()
        };
        for (id, track) in songs {
            let e = q.new_entry(track, EntryOrigin::Manual, None);
            q.entries.push(QueueEntry { id, ..e });
        }
        q.tidy_groups();
        q
    }

    pub(crate) fn entry_ids(&self) -> impl Iterator<Item = QueueEntryId> + '_ {
        self.entries.iter().map(|e| e.id)
    }

    pub(crate) fn last_group_id(&self) -> u64 {
        self.next_link_id
    }

    /// Groups songs that are in the queue next to each other as they were in a playlist.
    /// With `among` only those entries. Songs that aren't all there stay as they are.
    pub fn adopt_groups(&mut self, among: Option<&[QueueEntryId]>, groups: &[GroupSongs]) {
        let among: Option<HashSet<_>> = among.map(|a| a.iter().copied().collect());
        let grouped = self.group_of();
        let mut from = 0;
        for g in groups.iter().filter(|g| g.tracks.len() > 1) {
            let fits = |run: &[QueueEntry]| {
                run.iter().zip(&g.tracks).all(|(e, t)| {
                    e.track.id == *t
                        && !grouped.contains_key(&e.id)
                        && among.as_ref().is_none_or(|a| a.contains(&e.id))
                })
            };
            let rest = self.entries.get(from..).unwrap_or_default();
            let Some(at) = rest.windows(g.tracks.len()).position(fits) else {
                continue;
            };
            let run = from + at..from + at + g.tracks.len();
            from = run.end;
            let entries: Vec<_> = self.entries[run].iter().map(|e| e.id).collect();
            let order: Vec<_> = self.entry_ids().collect();
            self.next_link_id += 1;
            self.groups.push(QueueGroup {
                id: self.next_link_id,
                name: g.name.clone(),
                homes: homes(&order, &entries.iter().copied().collect()),
                entries,
                while_shuffled: self.original.is_some(),
            });
        }
        self.bump();
    }

    // ---- several songs at once -------------------------------------------------------

    /// Moves entries next to each other, in the order given. The first ends up at index
    /// `to`, counted without them. Dropped inside a group they join it; moved away from
    /// their group they leave it.
    pub fn move_entries(
        &mut self,
        expected: Option<u64>,
        ids: &[QueueEntryId],
        to: usize,
    ) -> Result<()> {
        self.check(expected)?;
        self.check_entries(ids)?;
        self.remember();
        self.place(ids, to);
        self.bump();
        Ok(())
    }

    /// Removes entries. If the current one is among them, the next that stays takes over.
    pub fn remove_entries(&mut self, expected: Option<u64>, ids: &[QueueEntryId]) -> Result<()> {
        self.check(expected)?;
        self.check_entries(ids)?;
        self.remember();
        let gone: HashSet<_> = ids.iter().copied().collect();
        if let Some(u) = &mut self.undo {
            u.removed = (self.entries.iter())
                .filter(|e| gone.contains(&e.id))
                .cloned()
                .collect();
        }
        let now = self.current_index().filter(|i| {
            let e = &self.entries[*i];
            gone.contains(&e.id)
        });
        // The entry after it takes over. Removing the last entry doesn't jump back to the
        // previous one: the queue has run out (repeat-all wraps to the start).
        let next = now.and_then(|i| {
            let stays = |e: &&QueueEntry| !gone.contains(&e.id);
            let first = self.entries.iter().find(stays);
            let after = self.entries[i..].iter().find(stays);
            let again = (self.loop_start().filter(|_| self.loops_here()))
                .and_then(|from| self.entries[from..i].iter().find(stays));
            let next = if again.is_some() {
                again
            } else if self.repeat == super::RepeatMode::All {
                after.or(first)
            } else {
                after
            };
            next.map(|e| e.id)
        });
        self.drop_ids(ids);
        if now.is_some() {
            self.current = None;
            if let Some(e) = next {
                self.make_current(e);
            }
        }
        self.bump();
        Ok(())
    }

    /// Mixes entries that are still to come, next to each other where the first of them
    /// is. The current entry and those before it stay. Deterministic for a seed.
    pub fn shuffle_entries(
        &mut self,
        expected: Option<u64>,
        ids: &[QueueEntryId],
        seed: u64,
    ) -> Result<()> {
        self.check(expected)?;
        self.check_entries(ids)?;
        let from = self.current_index().map_or(0, |i| i + 1);
        let old: Vec<_> = (self.entries[from..].iter().map(|e| e.id))
            .filter(|e| ids.contains(e))
            .collect();
        if old.len() < 2 {
            return Err(Error::invalid("there is nothing left to shuffle"));
        }
        self.remember();
        let mut new = old.clone();
        super::shuffle_in_place(&mut new, seed);
        if new == old {
            new.rotate_left(1);
        }
        let mut to = self.index_of(old[0]).unwrap_or(from);
        let group = self.group_at(to);
        if old
            .iter()
            .any(|e| self.index_of(*e).and_then(|i| self.group_at(i)) != group)
        {
            // They aren't one group's, so they don't join the one they are gathered in.
            to = self.outside(to, &new);
        }
        self.place(&new, to);
        self.bump();
        Ok(())
    }

    /// Index `to` counted without `ids`, moved after a group it would then be inside of.
    fn outside(&self, to: usize, ids: &[QueueEntryId]) -> usize {
        let mut rest: Vec<_> = (self.entries.iter().enumerate())
            .filter(|(_, e)| !ids.contains(&e.id))
            .map(|(i, _)| (i, self.group_at(i)))
            .collect();
        let mut at = rest.iter().filter(|(i, _)| *i < to).count();
        rest.push((usize::MAX, None));
        while at > 0 && rest[at].1.is_some() && rest[at].1 == rest[at - 1].1 {
            at += 1;
        }
        at
    }

    // ---- groups ----------------------------------------------------------------------

    /// Puts entries together, in the order given, where the first of them that is still
    /// to come was. The current entry leads if it is one of them, so none is passed over.
    /// Returns the group's ID.
    pub fn group_entries(&mut self, expected: Option<u64>, ids: &[QueueEntryId]) -> Result<u64> {
        self.check(expected)?;
        self.check_entries(ids)?;
        if ids.len() < 2 {
            return Err(Error::invalid("a group needs at least two songs"));
        }
        self.remember();
        let mut ids = ids.to_vec();
        if let Some(i) = ids.iter().position(|e| Some(*e) == self.current) {
            let e = ids.remove(i);
            ids.insert(0, e);
        }
        let set: HashSet<_> = ids.iter().copied().collect();
        let order: Vec<_> = self.entries.iter().map(|e| e.id).collect();
        let homes = homes(&order, &set);
        let next = self.current_index().unwrap_or(0);
        let place: HashMap<_, _> = order.iter().enumerate().map(|(i, e)| (*e, i)).collect();
        let at = (ids.iter().map(|e| place[e]))
            .find(|i| *i >= next)
            .unwrap_or(place[&ids[0]]);
        let mut to = order[..at].iter().filter(|e| !set.contains(e)).count();
        self.leave_groups(&set);
        self.lift(&ids);
        to = self.past_group(to);
        self.drop_at(&ids, to);
        self.next_link_id += 1;
        let id = self.next_link_id;
        self.groups.push(QueueGroup {
            id,
            name: None,
            entries: ids,
            homes,
            while_shuffled: self.original.is_some(),
        });
        self.bump();
        Ok(id)
    }

    /// Names a group; an empty name takes it away.
    pub fn rename_group(&mut self, expected: Option<u64>, group: u64, name: &str) -> Result<()> {
        self.check(expected)?;
        let name = name.trim();
        if name.chars().count() > MAX_GROUP_NAME {
            return Err(Error::invalid("this name is too long"));
        }
        let g = (self.groups.iter_mut().find(|g| g.id == group))
            .ok_or_else(|| Error::not_found("group"))?;
        g.name = Some(name.to_owned()).filter(|n| !n.is_empty());
        self.bump();
        Ok(())
    }

    /// Takes songs out of a group, or with `None` ends it. Each goes back right after the
    /// entry it used to follow, if that one is playing or still to come; or else right
    /// before the one that used to follow; or else it stays where the group is. The current
    /// entry and those before it stay too, so nothing is played twice or passed over.
    pub fn ungroup(
        &mut self,
        expected: Option<u64>,
        group: u64,
        ids: Option<&[QueueEntryId]>,
    ) -> Result<()> {
        self.check(expected)?;
        let g = (self.groups.iter())
            .find(|g| g.id == group)
            .cloned()
            .ok_or_else(|| Error::not_found("group"))?;
        let mut out: HashSet<QueueEntryId> = match ids {
            Some(ids) => {
                self.check_entries(ids)?;
                ids.iter().copied().collect()
            }
            None => g.entries.iter().copied().collect(),
        };
        if out.iter().any(|e| !g.entries.contains(e)) {
            return Err(Error::invalid("a song isn't in this group"));
        }
        self.remember();
        if let Some(c) = self.current.filter(|c| out.contains(c)) {
            // Those before it have played; left in the group, they would play again.
            out.extend(g.entries.iter().take_while(|e| **e != c));
        }
        if g.entries.len() < out.len() + 2 {
            // What would be left isn't a group.
            out.extend(&g.entries);
        }
        self.leave_groups(&out);
        let homes: HashMap<_, _> = g.homes.iter().map(|h| (h.entry, *h)).collect();
        let known = g.homes.iter().map(|h| h.entry);
        let others = g.entries.iter().copied();
        let mut stayed: Option<QueueEntryId> = None;
        for e in known.chain(others.filter(|e| !homes.contains_key(e))) {
            let (true, Some(i)) = (out.contains(&e), self.index_of(e)) else {
                continue;
            };
            let now = self.current_index();
            let to_come = now.is_none_or(|n| i > n);
            let place = |id: Option<QueueEntryId>, from: usize| {
                id.and_then(|id| self.index_of(id))
                    .filter(|at| now.is_none_or(|n| *at >= n + from))
            };
            let at = homes.get(&e).filter(|_| to_come).and_then(|h| {
                place(h.after, 0)
                    .map(|at| at + 1)
                    .or_else(|| place(h.before, 1))
            });
            let entry = self.entries.remove(i);
            let at = match at {
                Some(at) => self.past_group(at - usize::from(at > i)),
                // It stays, but not in the middle of what is left of the group.
                None if self.around(i).is_none() => i,
                None if !to_come => self.before_group(i),
                None => {
                    let last = stayed.and_then(|s| self.index_of(s));
                    stayed = Some(e);
                    last.map_or_else(|| self.past_group(i), |l| l + 1)
                }
            };
            self.entries.insert(at, entry);
        }
        self.bump();
        Ok(())
    }

    // ---- undo ------------------------------------------------------------------------

    /// Takes back the last move, removal, grouping or ungrouping. What was added since
    /// stays, after the entry it follows now; what plays goes on playing.
    pub fn undo_edit(&mut self, expected: Option<u64>) -> Result<()> {
        self.check(expected)?;
        let u = (self.undo.take()).ok_or_else(|| Error::not_found("an edit to undo"))?;
        let order: Vec<_> = self.entries.iter().map(|e| e.id).collect();
        let mut by_id: HashMap<_, _> = (self.entries.drain(..).chain(u.removed))
            .map(|e| (e.id, e))
            .collect();
        self.entries = (merged(&u.order, &order).iter())
            .filter_map(|e| by_id.remove(e))
            .collect();
        if let (Some(old), Some(now)) = (&u.original, &self.original) {
            self.original = Some(merged(old, now));
        }
        self.groups = u.groups;
        if self.current.is_none() {
            self.current = u.current.filter(|c| self.index_of(*c).is_some());
        }
        self.point = u.point;
        self.bump();
        Ok(())
    }

    /// Before an edit that can be undone.
    fn remember(&mut self) {
        self.undo = Some(Undo {
            order: self.entries.iter().map(|e| e.id).collect(),
            original: self.original.clone(),
            removed: Vec::new(),
            current: self.current,
            point: self.point,
            groups: self.groups.clone(),
        });
    }

    // ---- helpers ---------------------------------------------------------------------

    fn check_entries(&self, ids: &[QueueEntryId]) -> Result<()> {
        let set: HashSet<_> = ids.iter().copied().collect();
        if ids.is_empty() || set.len() != ids.len() {
            return Err(Error::invalid("each song must be named once"));
        }
        if self.entries.iter().filter(|e| set.contains(&e.id)).count() != ids.len() {
            return Err(Error::not_found("queue entry"));
        }
        Ok(())
    }

    fn group_at(&self, i: usize) -> Option<u64> {
        let e = self.entries.get(i)?.id;
        let g = self.groups.iter().find(|g| g.entries.contains(&e))?;
        Some(g.id)
    }

    /// The group that index `i` is inside of.
    fn around(&self, i: usize) -> Option<u64> {
        let g = self.group_at(i.checked_sub(1)?)?;
        (self.group_at(i) == Some(g)).then_some(g)
    }

    /// `i`, or if that is inside a group, the index after it.
    fn past_group(&self, mut i: usize) -> usize {
        while self.around(i).is_some() {
            i += 1;
        }
        i
    }

    fn before_group(&self, mut i: usize) -> usize {
        while self.around(i).is_some() {
            i -= 1;
        }
        i
    }

    fn leave_groups(&mut self, ids: &HashSet<QueueEntryId>) {
        for g in &mut self.groups {
            g.entries.retain(|e| !ids.contains(e));
        }
        self.groups.retain(|g| g.entries.len() > 1);
    }

    /// Takes entries out, to be put back with [`Queue::drop_at`].
    fn lift(&mut self, ids: &[QueueEntryId]) {
        let set: HashSet<_> = ids.iter().copied().collect();
        let (lifted, rest) = (self.entries.drain(..)).partition(|e| set.contains(&e.id));
        self.entries = rest;
        self.lifted = lifted;
    }

    fn drop_at(&mut self, ids: &[QueueEntryId], to: usize) {
        let mut by_id: HashMap<_, _> = self.lifted.drain(..).map(|e| (e.id, e)).collect();
        let block: Vec<_> = ids.iter().filter_map(|e| by_id.remove(e)).collect();
        let to = to.min(self.entries.len());
        self.entries.splice(to..to, block);
    }

    pub(super) fn place(&mut self, ids: &[QueueEntryId], to: usize) {
        self.lift(ids);
        let to = to.min(self.entries.len());
        let around = self.around(to);
        let above = to.checked_sub(1).and_then(|i| self.group_at(i));
        let below = self.group_at(to);
        self.drop_at(ids, to);
        let set: HashSet<_> = ids.iter().copied().collect();
        if around.is_some() {
            // They join it, by lying between its songs.
            self.leave_groups(&set);
            return;
        }
        for g in &mut self.groups {
            let own: HashSet<_> = (g.entries.iter().copied())
                .filter(|e| set.contains(e))
                .collect();
            if own.is_empty() {
                continue;
            }
            let run = |first: &mut dyn Iterator<Item = &QueueEntryId>| -> HashSet<_> {
                first.take_while(|e| own.contains(e)).copied().collect()
            };
            let mut keep = HashSet::new();
            if own.len() == g.entries.len() {
                // The whole group moved. It stays one if its songs were given in a row.
                let from = ids.iter().position(|e| own.contains(e)).unwrap_or(0);
                let whole = run(&mut ids[from..].iter());
                if whole.len() == own.len() {
                    keep = whole;
                }
            } else {
                // Only those that still touch it stay in it.
                if above == Some(g.id) {
                    keep.extend(run(&mut ids.iter()));
                }
                if below == Some(g.id) {
                    keep.extend(run(&mut ids.iter().rev()));
                }
            }
            g.entries.retain(|e| !own.contains(e) || keep.contains(e));
        }
    }

    /// After every edit: a group is what lies from its first to its last song, and is gone
    /// once fewer than two are left.
    pub(super) fn tidy_groups(&mut self) {
        for e in &mut self.entries {
            e.grouped = false;
        }
        if self.groups.is_empty() {
            return;
        }
        let place: HashMap<_, _> = (self.entries.iter().enumerate())
            .map(|(i, e)| (e.id, i))
            .collect();
        let entries = &mut self.entries;
        self.groups.retain_mut(|g| {
            let at = || g.entries.iter().filter_map(|e| place.get(e).copied());
            let (Some(first), Some(last)) = (at().min(), at().max()) else {
                return false;
            };
            if first == last && self.point == Some(QueuePoint::StopAfterGroup(g.id)) {
                // The music still stops after the song that is left.
                self.point = Some(QueuePoint::StopAfter(entries[first].id));
            }
            let run = &mut entries[first..=last];
            // Two groups never overlap; if they did, the older one would keep the songs.
            if run.len() < 2 || run.iter().any(|e| e.grouped) {
                return false;
            }
            for e in run.iter_mut() {
                e.grouped = true;
            }
            g.entries = run.iter().map(|e| e.id).collect();
            true
        });
    }

    /// After shuffling was undone, which scatters groups made or changed meanwhile: each
    /// comes together again, around the current entry or where its first song to come is.
    pub(super) fn gather_groups(&mut self) {
        let mut groups = std::mem::take(&mut self.groups);
        for g in &mut groups {
            if g.while_shuffled {
                let order: Vec<_> = self.entries.iter().map(|e| e.id).collect();
                let set = g.homes.iter().map(|h| h.entry).collect();
                g.homes = homes(&order, &set);
                g.while_shuffled = false;
            }
        }
        for g in groups {
            let now = self.current_index();
            let own = |e: &QueueEntry| g.entries.contains(&e.id);
            let anchor = if self.current().is_some_and(own) {
                now
            } else {
                let from = now.map_or(0, |n| n + 1);
                (self
                    .entries
                    .iter()
                    .skip(from)
                    .position(own)
                    .map(|i| i + from))
                .or_else(|| self.entries.iter().position(own))
            };
            if let Some(at) = anchor {
                let to = self.entries[..at].iter().filter(|e| !own(e)).count();
                self.lift(&g.entries);
                let to = self.past_group(to);
                self.drop_at(&g.entries, to);
            }
            self.groups.push(g);
        }
    }

    /// The group of each entry, for shuffling groups as one.
    pub(super) fn group_of(&self) -> HashMap<QueueEntryId, u64> {
        (self.groups.iter())
            .flat_map(|g| g.entries.iter().map(|e| (*e, g.id)))
            .collect()
    }
}
