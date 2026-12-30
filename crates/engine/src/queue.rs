//! Queue planner.
//!
//! Implements the queue rules of design v2.1 ("Queue, recommendations and history import")
//! and the `queue` stream and Queue commands of `docs/ui-contract.md`.
//!
//! Priority, highest first: explicit user actions and pinned entries; manual repeat and
//! linked-track rules; recommendations (radio); the end-of-queue fallback playlist.
//! - Every user edit carries the revision it was based on; a stale one is rejected.
//! - Manual additions go ahead of automatic (radio or fallback) entries.
//! - If A links to B and the user picks Play Next on C while A plays, C plays next and
//!   B stays pending.
//! - Link cycles are rejected.
//! - Radio refreshes never run during a drag, never replace manual, linked or pinned entries
//!   and never replace the committed next entry unless it is blocked.
//! - Each queue has an explicit end behaviour; a fallback playlist that would loop stops.
//! - A stop timer (autoplay blocked) overrides radio and fallback.
//! - A listener can make the queue stop after an entry or loop up to it, and link
//!   playlists that play after it (see `points`).
//! - Several entries can be moved or removed at once, and grouped (see `groups`).
//! - "Play temporarily" swaps in a temporary queue and restores the previous one after it.
//!
//! The planner is plain data with no I/O, so it can be persisted (serde) and tested alone.

mod groups;
mod moment;
mod points;

use std::collections::HashMap;

use music_core::{Error, PlaylistId, QueueEntryId, Result, Track, TrackId};
use serde::{Deserialize, Serialize};

pub(crate) use groups::Undo;
pub use groups::{MAX_GROUP_NAME, QueueGroup};
pub use points::{LinkedPlaylist, MAX_LINKED_PLAYLISTS, QueuePoint};

/// Why an entry is in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EntryOrigin {
    /// Picked by the user.
    #[default]
    Manual,
    /// Added by radio or recommendations.
    Radio,
    /// Added because a linked-track rule says it always follows the previous track.
    Linked,
    /// Added from the end-of-queue fallback playlist.
    Fallback,
}

impl EntryOrigin {
    fn is_automatic(self) -> bool {
        matches!(self, Self::Radio | Self::Fallback)
    }
}

/// Why a recommendation was picked (shown to the user; kept for learning).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub code: String,
    pub text: String,
    pub source: String,
    pub algorithm_version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueEntry {
    pub id: QueueEntryId,
    pub track: Track,
    pub origin: EntryOrigin,
    /// Protected from radio refreshes and "clear autoplay".
    pub pinned: bool,
    pub reason: Option<Reason>,
    /// Belongs to a moment, not to the listener's own queue: queued while one was on, by
    /// them or by the app. Such an entry never counts as general taste, also when it plays
    /// after the moment ended. See [`Queue::plays_for_moment`] for the listener's own.
    #[serde(default)]
    pub in_moment: bool,
    /// In a group, which makes a suggestion the listener's own.
    #[serde(default)]
    pub grouped: bool,
}

impl QueueEntry {
    /// Added by the app and neither pinned nor grouped, so the listener's own additions go ahead of it.
    fn is_loose(&self) -> bool {
        self.origin.is_automatic() && !self.pinned && !self.grouped
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    One,
    All,
    /// Play the current entry this many times in total, then move on.
    Count(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShuffleMode {
    #[default]
    Off,
    /// Shuffle entries after the current one.
    Tracks,
    /// Shuffle whole album runs after the current one, keeping each album's order.
    Albums,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EndBehaviour {
    #[default]
    Stop,
    /// Ask for radio tracks when the queue runs out.
    Radio,
    /// Play this playlist when the queue runs out.
    Fallback(PlaylistId),
}

/// Track `b` always plays right after track `a`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkRule {
    pub id: u64,
    pub a: TrackId,
    pub b: Track,
}

/// What happens when the current entry ends or the user skips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Advance {
    /// Play this entry (already made current).
    Play(QueueEntryId),
    /// The queue ran out and the end behaviour is radio: call [`Queue::refresh_radio`],
    /// then advance again.
    NeedRadio,
    /// The queue ran out: load this playlist with [`Queue::append_fallback`], then advance again.
    NeedFallback(PlaylistId),
    /// The listener's own entries ran out and a playlist is linked: load the next one with
    /// [`Queue::load_linked`], then advance again.
    NeedLinked,
    /// The temporary queue ended: the previous queue was restored; resume this entry here.
    RestorePrevious {
        entry: Option<QueueEntryId>,
        position_ms: u64,
    },
    /// Nothing more to play.
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The current entry finished: repeat-one and repeat-N apply.
    Ended,
    /// The user pressed Next: repeat-one and repeat-N don't hold the user back.
    Skip,
    /// The entry can't be played. Like [`Trigger::Skip`], but a stop after it still holds.
    Unplayable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueSnapshot {
    pub revision: u64,
    pub entries: Vec<QueueEntry>,
    pub current: Option<QueueEntryId>,
    pub shuffled: bool,
    pub shuffle: ShuffleMode,
    pub repeat: RepeatMode,
    pub end: EndBehaviour,
    pub temporary: bool,
    pub links: Vec<LinkRule>,
    pub point: Option<QueuePoint>,
    pub linked: Vec<LinkedPlaylist>,
    pub groups: Vec<QueueGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Saved {
    queue: Box<Queue>,
    position_ms: u64,
}

/// The play queue. Entries have their own IDs, so duplicates are fine.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Queue {
    entries: Vec<QueueEntry>,
    current: Option<QueueEntryId>,
    /// Order before shuffling; `Some` while shuffled.
    original: Option<Vec<QueueEntryId>>,
    shuffle: ShuffleMode,
    repeat: RepeatMode,
    /// How many times the current entry has finished (for repeat-N).
    plays_of_current: u32,
    end: EndBehaviour,
    links: Vec<LinkRule>,
    next_id: u64,
    next_link_id: u64,
    revision: u64,
    /// The queue that "Play temporarily" replaced.
    saved: Option<Saved>,
    #[serde(default)]
    point: Option<QueuePoint>,
    /// Playlists that play after the queue, in order.
    #[serde(default)]
    linked: Vec<LinkedPlaylist>,
    /// Songs left from a moment that ended. They play once, whatever repeats.
    #[serde(default)]
    passing: Vec<QueueEntryId>,
    /// See [`Queue::plays_for_moment`].
    #[serde(default)]
    shared_play: bool,
    #[serde(default)]
    groups: Vec<QueueGroup>,
    #[serde(skip)]
    pub(crate) undo: Option<Undo>,
    /// Entries on their way to another place, within one edit.
    #[serde(skip)]
    lifted: Vec<QueueEntry>,
    #[serde(skip)]
    dragging: bool,
    #[serde(skip)]
    autoplay_blocked: bool,
    #[serde(skip)]
    in_moment: bool,
}

impl Queue {
    // ---- reading -------------------------------------------------------------

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn is_temporary(&self) -> bool {
        self.saved.is_some()
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            revision: self.revision,
            entries: self.entries.clone(),
            current: self.current,
            shuffled: self.shuffle != ShuffleMode::Off,
            shuffle: self.shuffle,
            repeat: self.repeat,
            end: self.end.clone(),
            temporary: self.saved.is_some(),
            links: self.links.clone(),
            point: self.point,
            linked: self.linked.clone(),
            groups: self.groups.clone(),
        }
    }

    pub fn current(&self) -> Option<&QueueEntry> {
        self.current_index().map(|i| &self.entries[i])
    }

    /// The entry after the current one, honouring repeat-all and a loop. `None` when a
    /// linked playlist must be loaded first.
    pub fn peek_next(&self) -> Option<QueueEntryId> {
        let i = self.current_index()?;
        if self.loops_here() {
            return self.loop_start().map(|at| self.entries[at].id);
        }
        // Linked playlists go ahead of suggestions, and are part of what repeats.
        let linked = !self.linked.is_empty();
        match self.entries.get(i + 1) {
            Some(e) if !(linked && e.is_loose()) => Some(e.id),
            None if self.repeat == RepeatMode::All && !linked => self.entries.first().map(|e| e.id),
            _ => None,
        }
    }

    /// What should be preloaded for a gapless handoff when the current entry ends
    /// on its own. `None` when it repeats, playback stops, the queue runs out or a
    /// temporary queue is about to restore the previous one.
    pub fn planned_next(&self) -> Option<QueueEntryId> {
        if self.repeats_after(self.plays_of_current + 1) || self.stops_here() {
            return None;
        }
        self.peek_next()
    }

    /// Whether the current entry plays again once it has played `plays` times. Not while
    /// the queue has a stop or loop point, or it might never get there.
    fn repeats_after(&self, plays: u32) -> bool {
        self.point.is_none()
            && !self.is_passing()
            && match self.repeat {
                RepeatMode::One => true,
                RepeatMode::Count(n) => plays < n,
                _ => false,
            }
    }

    /// Number of entries after the current one.
    pub fn remaining(&self) -> usize {
        self.current_index()
            .map_or(self.entries.len(), |i| self.entries.len() - i - 1)
    }

    /// Whether radio should be topped up now: end behaviour is radio, nothing blocks
    /// autoplay, and fewer than `low_water` entries are left.
    pub fn wants_radio(&self, low_water: usize) -> bool {
        self.end == EndBehaviour::Radio
            && !self.autoplay_blocked
            && self.saved.is_none()
            && self.repeat != RepeatMode::All
            && !self.loops()
            && self.linked.is_empty()
            && self.current.is_some()
            && self.remaining() < low_water
    }

    /// The track radio continues from: the last entry that the listener chose
    /// (manual, linked or fallback), or the last entry when all are radio. What is left
    /// of a moment is used only when there is nothing else.
    pub fn radio_seed(&self) -> Option<&Track> {
        let general = self.entries.iter().any(|e| !e.in_moment);
        let from_last = || {
            let entries = self.entries.iter().rev();
            entries.filter(move |e| !general || !e.in_moment)
        };
        from_last()
            .find(|e| e.origin != EntryOrigin::Radio)
            .or_else(|| from_last().next())
            .map(|e| &e.track)
    }

    /// Whether `track` is already queued.
    pub fn contains_track(&self, track: &TrackId) -> bool {
        self.entries.iter().any(|e| &e.track.id == track)
    }

    pub fn end_behaviour(&self) -> &EndBehaviour {
        &self.end
    }

    pub fn peek_previous(&self) -> Option<QueueEntryId> {
        let i = self.current_index()?;
        i.checked_sub(1).map(|p| self.entries[p].id)
    }

    // ---- internal helpers ----------------------------------------------------

    fn bump(&mut self) {
        self.tidy_groups();
        self.settle_point();
        self.revision += 1;
    }

    fn check(&self, expected: Option<u64>) -> Result<()> {
        match expected {
            Some(e) if e != self.revision => Err(Error::StaleRevision {
                current: self.revision,
            }),
            _ => Ok(()),
        }
    }

    fn index_of(&self, id: QueueEntryId) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    fn current_index(&self) -> Option<usize> {
        self.current.and_then(|c| self.index_of(c))
    }

    fn new_entry(
        &mut self,
        track: Track,
        origin: EntryOrigin,
        reason: Option<Reason>,
    ) -> QueueEntry {
        self.next_id += 1;
        QueueEntry {
            id: QueueEntryId(self.next_id),
            track,
            origin,
            pinned: false,
            reason,
            in_moment: self.in_moment,
            grouped: false,
        }
    }

    /// Inserts entries at `at`, keeping the pre-shuffle order in step.
    fn insert_entries(&mut self, at: usize, new: Vec<QueueEntry>) -> Vec<QueueEntryId> {
        let ids: Vec<_> = new.iter().map(|e| e.id).collect();
        let after = at
            .checked_sub(1)
            .and_then(|i| self.entries.get(i))
            .map(|e| e.id);
        // In the pre-shuffle order, appends stay appends; other inserts go right after
        // the entry they follow in the shuffled order.
        let appending = at >= self.entries.len();
        if let Some(o) = &mut self.original {
            let pos = if appending {
                o.len()
            } else {
                after
                    .and_then(|a| o.iter().position(|x| *x == a))
                    .map_or(0, |p| p + 1)
            };
            for (k, id) in ids.iter().enumerate() {
                o.insert(pos + k, *id);
            }
        }
        for (k, e) in new.into_iter().enumerate() {
            self.entries.insert(at + k, e);
        }
        if self.current.is_none()
            && let Some(first) = ids.first()
        {
            self.make_current(*first);
        }
        ids
    }

    /// Where manual additions go: after the current entry and any manual or linked
    /// entries, ahead of the first automatic (radio or fallback) entry.
    fn manual_insert_index(&self) -> usize {
        let start = self.current_index().map_or(0, |i| i + 1);
        self.entries[start..]
            .iter()
            .position(QueueEntry::is_loose)
            .map_or(self.entries.len(), |p| start + p)
    }

    /// Makes `id` current and applies linked-track rules for it.
    fn make_current(&mut self, id: QueueEntryId) {
        if self.current != Some(id) {
            self.plays_of_current = 0;
            self.shared_play = false;
        }
        self.current = Some(id);
        self.apply_links();
    }

    /// If the current track has a link rule and its partner isn't already next,
    /// insert the partner right after it.
    fn apply_links(&mut self) {
        let Some(i) = self.current_index() else {
            return;
        };
        let track_id = &self.entries[i].track.id;
        let in_moment = self.entries[i].in_moment;
        let Some(rule) = self.links.iter().find(|r| &r.a == track_id).cloned() else {
            return;
        };
        if self
            .entries
            .get(i + 1)
            .is_some_and(|n| n.track.id == rule.b.id)
        {
            return;
        }
        let mut entry = self.new_entry(rule.b, EntryOrigin::Linked, None);
        entry.in_moment = in_moment;
        self.insert_entries(i + 1, vec![entry]);
    }

    fn would_cycle(&self, a: &TrackId, b: &TrackId) -> bool {
        // Adding a→b creates a cycle if b already reaches a.
        let next: HashMap<&TrackId, &TrackId> =
            self.links.iter().map(|r| (&r.a, &r.b.id)).collect();
        let mut at = b;
        for _ in 0..=self.links.len() {
            if at == a {
                return true;
            }
            match next.get(at) {
                Some(n) => at = n,
                None => return false,
            }
        }
        true
    }

    // ---- user edits (revision-checked) ---------------------------------------

    /// Appends manual entries without a revision check (for internal callers).
    pub fn append(&mut self, tracks: Vec<Track>) -> Vec<QueueEntryId> {
        let new: Vec<_> = tracks
            .into_iter()
            .map(|t| self.new_entry(t, EntryOrigin::Manual, None))
            .collect();
        let at = self.manual_insert_index();
        let ids = self.insert_entries(at, new);
        self.bump();
        ids
    }

    /// "Add to queue": after other manual entries, ahead of radio and fallback.
    pub fn add_to_queue(
        &mut self,
        expected: Option<u64>,
        tracks: Vec<Track>,
    ) -> Result<Vec<QueueEntryId>> {
        self.check(expected)?;
        Ok(self.append(tracks))
    }

    /// "Play next": right after the current entry, ahead of a pending linked track.
    pub fn play_next(&mut self, expected: Option<u64>, track: Track) -> Result<QueueEntryId> {
        self.check(expected)?;
        let at = self.current_index().map_or(0, |i| i + 1);
        let entry = self.new_entry(track, EntryOrigin::Manual, None);
        let ids = self.insert_entries(at, vec![entry]);
        self.bump();
        Ok(ids[0])
    }

    /// Removes an entry. Removing the current entry makes the next one current.
    pub fn remove(&mut self, expected: Option<u64>, id: QueueEntryId) -> Result<()> {
        self.remove_entries(expected, &[id])
    }

    /// Moves an entry so it ends up at zero-based index `to`.
    pub fn move_entry(&mut self, expected: Option<u64>, id: QueueEntryId, to: usize) -> Result<()> {
        self.move_entries(expected, &[id], to)
    }

    pub fn pin(&mut self, expected: Option<u64>, id: QueueEntryId, on: bool) -> Result<()> {
        self.check(expected)?;
        let i = self
            .index_of(id)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        self.entries[i].pinned = on;
        self.bump();
        Ok(())
    }

    pub fn set_repeat(&mut self, expected: Option<u64>, mode: RepeatMode) -> Result<()> {
        self.check(expected)?;
        if mode == RepeatMode::Count(0) {
            return Err(Error::invalid("repeat count must be at least 1"));
        }
        self.repeat = mode;
        self.plays_of_current = 0;
        self.passing.clear();
        self.bump();
        Ok(())
    }

    /// Shuffles everything after the current entry. Deterministic for a seed, so a
    /// synced device reproduces the same order. `Off` restores the exact original order.
    /// The songs before a stop or loop point stay before it, and those after it after.
    pub fn set_shuffle(
        &mut self,
        expected: Option<u64>,
        mode: ShuffleMode,
        seed: u64,
    ) -> Result<()> {
        self.check(expected)?;
        self.unshuffle();
        self.undo = None;
        if mode != ShuffleMode::Off {
            self.original = Some(self.entries.iter().map(|e| e.id).collect());
            let start = self.current_index().map_or(0, |i| i + 1);
            let mut tail: Vec<QueueEntry> = self.entries.drain(start..).collect();
            let shuffler = Shuffler {
                mode,
                seed,
                groups: self.group_of(),
            };
            let point = self
                .point_entry()
                .and_then(|p| tail.iter().position(|e| e.id == p));
            if let Some(at) = point {
                let after = tail.split_off(at + 1);
                let last = tail.pop();
                shuffler.append(&mut self.entries, tail, last.as_ref());
                self.entries.extend(last);
                tail = after;
            }
            shuffler.append(&mut self.entries, tail, None);
        }
        self.shuffle = mode;
        self.bump();
        Ok(())
    }

    pub fn set_end_behaviour(&mut self, expected: Option<u64>, end: EndBehaviour) -> Result<()> {
        self.check(expected)?;
        self.end = end;
        self.bump();
        Ok(())
    }

    /// Removes unpinned radio and fallback entries after the current one.
    pub fn clear_autoplay(&mut self, expected: Option<u64>) -> Result<()> {
        self.check(expected)?;
        let start = self.current_index().map_or(0, |i| i + 1);
        let drop: Vec<QueueEntryId> = self.entries[start..]
            .iter()
            .filter(|e| e.is_loose())
            .map(|e| e.id)
            .collect();
        self.drop_ids(&drop);
        self.bump();
        Ok(())
    }

    /// Empties the queue, linked playlists included (linked tracks and settings stay).
    pub fn clear(&mut self, expected: Option<u64>) -> Result<()> {
        self.check(expected)?;
        self.entries.clear();
        self.original = self.original.as_ref().map(|_| Vec::new());
        self.current = None;
        self.plays_of_current = 0;
        self.linked.clear();
        self.undo = None;
        self.bump();
        Ok(())
    }

    /// Track `b` always plays after track `a`. Cycles are rejected.
    pub fn link(&mut self, expected: Option<u64>, a: TrackId, b: Track) -> Result<u64> {
        self.check(expected)?;
        if self.links.iter().any(|r| r.a == a) {
            return Err(Error::invalid("this track already has a linked track"));
        }
        if self.would_cycle(&a, &b.id) {
            return Err(Error::CycleRejected);
        }
        self.next_link_id += 1;
        let id = self.next_link_id;
        self.links.push(LinkRule { id, a, b });
        self.apply_links();
        self.bump();
        Ok(id)
    }

    /// Removes a link rule. Already-queued linked entries stay.
    pub fn unlink(&mut self, expected: Option<u64>, rule_id: u64) -> Result<()> {
        self.check(expected)?;
        let before = self.links.len();
        self.links.retain(|r| r.id != rule_id);
        if self.links.len() == before {
            return Err(Error::not_found("link rule"));
        }
        self.bump();
        Ok(())
    }

    /// While the user drags an entry, radio refreshes are refused.
    pub fn set_dragging(&mut self, on: bool) {
        self.dragging = on;
    }

    /// A stop timer blocks radio and fallback (it overrides autoplay).
    pub fn set_autoplay_blocked(&mut self, on: bool) {
        self.autoplay_blocked = on;
    }

    // ---- automatic edits -----------------------------------------------------

    /// Replaces unpinned radio entries after the committed next entry with `tracks`.
    /// Manual, linked, fallback and pinned entries stay, and so does the committed next
    /// entry unless `blocked` says it was blocked. Blocked tracks aren't added.
    pub fn refresh_radio(
        &mut self,
        expected: u64,
        tracks: Vec<(Track, Reason)>,
        blocked: impl Fn(&Track) -> bool,
    ) -> Result<()> {
        if self.dragging {
            return Err(Error::StaleRevision {
                current: self.revision,
            });
        }
        self.check(Some(expected))?;
        let start = self.current_index().map_or(0, |i| i + 1);
        let committed = self.entries.get(start).map(|e| e.id);
        let drop: Vec<QueueEntryId> = self.entries[start..]
            .iter()
            .filter(|e| e.origin == EntryOrigin::Radio && e.is_loose())
            .filter(|e| Some(e.id) != committed || blocked(&e.track))
            .map(|e| e.id)
            .collect();
        self.drop_ids(&drop);
        let new: Vec<_> = tracks
            .into_iter()
            .filter(|(t, _)| !blocked(t))
            .map(|(t, r)| self.new_entry(t, EntryOrigin::Radio, Some(r)))
            .collect();
        let at = self.entries.len();
        self.insert_entries(at, new);
        self.bump();
        Ok(())
    }

    /// Adds automatic picks at the end.
    pub fn append_picks(&mut self, picks: Vec<(Track, Reason)>) {
        let new = picks
            .into_iter()
            .map(|(t, r)| self.new_entry(t, EntryOrigin::Radio, Some(r)))
            .collect();
        let at = self.entries.len();
        self.insert_entries(at, new);
        self.bump();
    }

    /// Adds the fallback playlist's tracks at the end.
    pub fn append_fallback(&mut self, tracks: Vec<Track>) -> Vec<QueueEntryId> {
        let new: Vec<_> = tracks
            .into_iter()
            .map(|t| self.new_entry(t, EntryOrigin::Fallback, None))
            .collect();
        let at = self.entries.len();
        let ids = self.insert_entries(at, new);
        self.bump();
        ids
    }

    fn drop_ids(&mut self, ids: &[QueueEntryId]) {
        self.save_point_from(ids);
        self.entries.retain(|e| !ids.contains(&e.id));
        if let Some(o) = &mut self.original {
            o.retain(|x| !ids.contains(x));
        }
    }

    // ---- moving through the queue ----------------------------------------------

    /// Makes `id` current (the user picked it). Applies its link rule.
    pub fn set_current(&mut self, id: QueueEntryId) -> Result<()> {
        self.index_of(id)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        if self.current != Some(id) {
            let last = self.current;
            self.make_current(id);
            self.let_pass(last);
            self.bump();
        }
        Ok(())
    }

    /// Decides what plays after the current entry ends or is skipped.
    pub fn advance(&mut self, trigger: Trigger) -> Advance {
        let last = self.current;
        if trigger == Trigger::Ended {
            self.shared_play = false;
        }
        let step = self.step(trigger);
        self.let_pass(last);
        step
    }

    fn step(&mut self, trigger: Trigger) -> Advance {
        let Some(i) = self.current_index() else {
            return Advance::Stop;
        };
        let stops = self.stops_here() && trigger != Trigger::Skip;
        if trigger == Trigger::Ended {
            self.plays_of_current += 1;
            if self.repeats_after(self.plays_of_current) {
                return Advance::Play(self.entries[i].id);
            }
        }
        let next = self.peek_next();
        if stops {
            // Play goes on with the next entry, or the last one again if there is none.
            self.point = None;
            if let Some(next) = next {
                self.make_current(next);
            }
            self.bump();
            return Advance::Stop;
        }
        if let Some(next) = next {
            self.make_current(next);
            self.bump();
            return Advance::Play(next);
        }
        if !self.linked.is_empty() {
            return Advance::NeedLinked;
        }
        if self.saved.is_some() {
            return self.restore_previous();
        }
        if self.autoplay_blocked {
            return Advance::Stop;
        }
        match &self.end {
            EndBehaviour::Stop => Advance::Stop,
            EndBehaviour::Radio => Advance::NeedRadio,
            // The fallback already ran to its end: stop rather than loop forever.
            EndBehaviour::Fallback(_) if self.entries[i].origin == EntryOrigin::Fallback => {
                Advance::Stop
            }
            EndBehaviour::Fallback(p) => Advance::NeedFallback(p.clone()),
        }
    }

    /// Like [`Queue::advance`] when the next linked playlist can't be loaded now: moves on
    /// to what comes after it. The playlist stays linked, to be tried again.
    pub fn advance_past_linked(&mut self, trigger: Trigger) -> Advance {
        let linked = self.take_linked();
        let step = self.advance(trigger);
        self.relink(linked);
        step
    }

    // ---- play temporarily ------------------------------------------------------

    /// Plays `tracks` now and restores the current queue (and `position_ms` in its
    /// current entry) when they end. Calling it again replaces the temporary tracks.
    pub fn play_temporarily(
        &mut self,
        tracks: Vec<Track>,
        position_ms: u64,
    ) -> Result<QueueEntryId> {
        if tracks.is_empty() {
            return Err(Error::invalid("nothing to play"));
        }
        let saved = match self.saved.take() {
            Some(s) => s,
            None => Saved {
                queue: Box::new(self.clone()),
                position_ms,
            },
        };
        let (links, next_id, next_link_id, revision) = (
            self.links.clone(),
            self.next_id,
            self.next_link_id,
            self.revision,
        );
        *self = Queue {
            links,
            next_id,
            next_link_id,
            revision,
            saved: Some(saved),
            in_moment: self.in_moment,
            ..Queue::default()
        };
        let ids = self.append(tracks);
        Ok(ids[0])
    }

    /// Ends "Play temporarily" early, restoring the previous queue.
    pub fn restore_previous(&mut self) -> Advance {
        let Some(saved) = self.saved.take() else {
            return Advance::Stop;
        };
        let revision = self.revision.max(saved.queue.revision) + 1;
        let next_id = self.next_id.max(saved.queue.next_id);
        *self = *saved.queue;
        self.revision = revision;
        self.next_id = next_id;
        Advance::RestorePrevious {
            entry: self.current,
            position_ms: saved.position_ms,
        }
    }

    /// Undoes shuffling, keeping entries added since.
    fn unshuffle(&mut self) {
        let Some(order) = self.original.take() else {
            return;
        };
        let mut by_id: HashMap<_, _> = self.entries.drain(..).map(|e| (e.id, e)).collect();
        self.entries = order
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect();
        // Anything missing from the recorded order (should not happen) goes at the end.
        let mut rest: Vec<_> = by_id.into_values().collect();
        rest.sort_by_key(|e| e.id);
        self.entries.extend(rest);
        self.gather_groups();
        self.shuffle = ShuffleMode::Off;
    }
}

struct Shuffler {
    mode: ShuffleMode,
    seed: u64,
    groups: HashMap<QueueEntryId, u64>,
}

impl Shuffler {
    /// Shuffles `entries` onto the end of `queue`. A group stays in one piece, also one that
    /// goes on from the end of `queue` or into `next`, the entry that will follow.
    fn append(
        &self,
        queue: &mut Vec<QueueEntry>,
        mut entries: Vec<QueueEntry>,
        next: Option<&QueueEntry>,
    ) {
        let group = |e: &QueueEntry| self.groups.get(&e.id).copied();
        if let Some(g) = queue.last().and_then(group) {
            let n = entries.iter().take_while(|e| group(e) == Some(g)).count();
            queue.extend(entries.drain(..n));
        }
        let mut last = Vec::new();
        if let Some(g) = next.and_then(group) {
            let n = (entries.iter().rev())
                .take_while(|e| group(e) == Some(g))
                .count();
            last = entries.split_off(entries.len() - n);
        }
        let mut runs = self.runs(entries);
        shuffle_in_place(&mut runs, self.seed);
        queue.extend(runs.into_iter().flatten());
        queue.append(&mut last);
    }

    /// What is shuffled as one: groups, and in album mode consecutive entries of an album.
    fn runs(&self, entries: Vec<QueueEntry>) -> Vec<Vec<QueueEntry>> {
        let key = |e: &QueueEntry| {
            let group = self.groups.get(&e.id).copied();
            let album = (e.track.album.as_ref())
                .filter(|_| self.mode == ShuffleMode::Albums && group.is_none())
                .and_then(|a| a.id.clone());
            (group.is_some() || album.is_some()).then_some((group, album))
        };
        let mut runs: Vec<Vec<QueueEntry>> = Vec::new();
        for e in entries {
            let k = key(&e);
            match runs.last_mut() {
                Some(run) if k.is_some() && run.last().and_then(key) == k => run.push(e),
                _ => runs.push(vec![e]),
            }
        }
        runs
    }
}

/// Fisher–Yates with xorshift64: deterministic per seed, no extra dependency.
pub(crate) fn shuffle_in_place<T>(items: &mut [T], seed: u64) {
    let mut rng = seed | 1;
    for i in (1..items.len()).rev() {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        items.swap(i, (rng % (i as u64 + 1)) as usize);
    }
}
