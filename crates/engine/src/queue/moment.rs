//! What a moment does to the queue: it plays from a queue of its own, and the one from
//! before comes back as it was, with the song that is playing let to finish first.

use music_core::{QueueEntryId, Track};

use super::{EndBehaviour, EntryOrigin, LinkedPlaylist, Queue, QueueEntry, QueuePoint, RepeatMode};

impl Queue {
    /// Whether entries added from now on belong to a moment. Songs that come from a
    /// linked playlist or track go by that instead.
    pub fn set_in_moment(&mut self, on: bool) {
        self.in_moment = on;
    }

    /// Whether what is playing now is part of a moment, also after that ended. The entry
    /// itself can be the listener's own: a moment can start from the song that is playing,
    /// and then only this one play is the moment's.
    pub(crate) fn plays_for_moment(&self) -> bool {
        self.shared_play || self.current().is_some_and(|e| e.in_moment)
    }

    /// The current song starts from the beginning, so that is another play of it.
    pub(crate) fn plays_anew(&mut self) {
        self.shared_play = false;
    }

    /// Where the listener's next addition will be counted from, for [`Queue::added_since`].
    pub(crate) fn mark(&self) -> u64 {
        self.next_id
    }

    /// The songs the listener added since `mark`, each with whether it is still to come.
    pub(crate) fn added_since(&self, mark: u64) -> Vec<(Track, bool)> {
        let next = self.current_index().map_or(0, |i| i + 1);
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.id.0 > mark && e.in_moment && e.origin == EntryOrigin::Manual)
            .map(|(i, e)| (e.track.clone(), i >= next))
            .collect()
    }

    pub(crate) fn linked_in_moment(&self) -> Vec<LinkedPlaylist> {
        let mut l = self.linked.clone();
        l.retain(|l| l.in_moment);
        l
    }

    /// A copy without what belongs to a moment: the queue to go back to.
    pub(crate) fn without_moment(&self) -> Queue {
        let mut q = self.clone();
        let gone: Vec<QueueEntryId> = (q.entries.iter())
            .filter(|e| e.in_moment)
            .map(|e| e.id)
            .collect();
        let from = q.current_index().unwrap_or(q.entries.len());
        q.current = q.entries[from..]
            .iter()
            .find(|e| !e.in_moment)
            .map(|e| e.id);
        q.drop_ids(&gone);
        q.linked.retain(|l| !l.in_moment);
        q.passing.clear();
        q.shared_play = false;
        q
    }

    /// Empties the queue for a moment, with nothing repeating or shuffled. The rules for
    /// linked tracks stay. With `keep_current` the song that is playing plays on in it.
    pub(crate) fn start_moment(&mut self, keep_current: bool) {
        let current = self.current().filter(|_| keep_current).cloned();
        *self = Queue {
            current: current.as_ref().map(|e| e.id),
            entries: current
                .into_iter()
                .map(|e| QueueEntry {
                    in_moment: true,
                    ..e
                })
                .collect(),
            links: std::mem::take(&mut self.links),
            next_id: self.next_id,
            next_link_id: self.next_link_id,
            revision: self.revision,
            autoplay_blocked: self.autoplay_blocked,
            in_moment: true,
            ..Queue::default()
        };
        self.bump();
    }

    /// Entry and link IDs from now on differ from those in `other`.
    pub(crate) fn number_after(&mut self, other: &Queue) {
        self.next_id = self.next_id.max(other.next_id);
        self.next_link_id = self.next_link_id.max(other.next_link_id);
    }

    /// Ends a moment: `before` takes over again. The song that is playing and what the
    /// listener added in the moment go in where `before` was left, and play once. `heard`:
    /// the song `before` was at played on in the moment, so it isn't played again.
    ///
    /// Returns whether nothing follows. The moment's suggestions then stay, so the music
    /// doesn't run out until there are others.
    pub(crate) fn go_back_to(&mut self, before: Queue, heard: bool) -> bool {
        self.in_moment = false;
        let shared = before.current.filter(|_| heard);
        if (before.entries.iter()).any(|e| Some(e.id) != shared && self.index_of(e.id).is_some()) {
            // It is back already: the app was closed before that could be written down.
            return false;
        }
        let mut q = before;
        // A stop or loop at the song itself is still to come.
        let played = heard && q.point_entry() != q.current;
        let mut at = q
            .current_index()
            .map_or(q.entries.len(), |i| i + usize::from(played));

        let stop = self.point_entry();
        let now = self.current_index();
        let mut coming = self.entries.split_off(now.map_or(0, |i| i + 1));
        let playing = now.and_then(|i| self.entries.get(i).cloned());
        let nothing_follows = playing.is_some()
            && coming.iter().all(QueueEntry::is_loose)
            && at >= q.entries.len()
            && (q.repeat != RepeatMode::All || q.entries.is_empty())
            && !q.loops()
            && q.linked.is_empty()
            && self.linked.is_empty()
            && !matches!(q.end, EndBehaviour::Fallback(_));
        if !nothing_follows {
            coming.retain(|e| !e.is_loose());
        }
        coming.retain(|e| q.index_of(e.id).is_none());

        let mut new = Vec::new();
        q.shared_play = false;
        if let Some(e) = playing.clone() {
            match q.index_of(e.id) {
                // The listener's own entry stays theirs, or the next moment would take it.
                Some(i) => {
                    q.shared_play = true;
                    at = i + 1;
                }
                None => new.push(e),
            }
        }
        new.append(&mut coming);
        q.passing = new
            .iter()
            .filter(|e| !e.is_loose() || playing.as_ref().is_some_and(|p| p.id == e.id))
            .map(|e| e.id)
            .collect();
        let resume = q.entries.get(at).map(|e| e.id);
        q.current = playing
            .map(|e| e.id)
            .or(new.first().map(|e| e.id))
            .or(resume)
            .or(q.current);
        q.insert_entries(at, new);

        q.links = std::mem::take(&mut self.links);
        // The later ones give way if two should overlap.
        q.groups.append(&mut self.groups);
        q.number_after(self);
        q.linked.append(&mut self.linked);
        // What the listener asked for in the moment and hasn't happened yet.
        if self.end != EndBehaviour::Radio {
            q.end = self.end.clone();
        }
        if let Some(QueuePoint::StopAfter(_) | QueuePoint::StopAfterGroup(_)) = self.point
            && stop.is_some_and(|e| q.index_of(e).is_some())
        {
            q.point = self.point;
        }
        q.plays_of_current = self.plays_of_current;
        q.revision = self.revision.max(q.revision);
        q.autoplay_blocked = self.autoplay_blocked;
        *self = q;
        self.bump();
        nothing_follows
    }

    /// Whether the current entry is a song of an ended moment, which plays only once.
    pub(super) fn is_passing(&self) -> bool {
        self.current.is_some_and(|c| self.passing.contains(&c))
    }

    /// After the current entry changed: a passing song that was `last` doesn't come round
    /// again when the queue repeats.
    pub(super) fn let_pass(&mut self, last: Option<QueueEntryId>) {
        let Some(last) = last.filter(|l| self.current != Some(*l)) else {
            return;
        };
        let count = self.passing.len();
        self.passing.retain(|p| *p != last);
        if self.passing.len() < count && (self.repeat == RepeatMode::All || self.loops()) {
            self.drop_ids(&[last]);
        }
    }
}
