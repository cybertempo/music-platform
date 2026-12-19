use music_core::{Error, QueueEntryId, Result, Track};

#[derive(Debug, Clone, PartialEq)]
pub struct QueueEntry {
    pub id: QueueEntryId,
    pub track: Track,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueSnapshot {
    pub revision: u64,
    pub entries: Vec<QueueEntry>,
    pub current: Option<QueueEntryId>,
    pub shuffled: bool,
    pub repeat: RepeatMode,
}

/// Play queue. Entries have their own ids so duplicates are fine. Shuffle keeps
/// the original order so turning it off restores exactly what the user built.
#[derive(Debug, Default)]
pub struct Queue {
    entries: Vec<QueueEntry>,
    current: Option<QueueEntryId>,
    /// Order before shuffling; `Some` while shuffled.
    original: Option<Vec<QueueEntryId>>,
    repeat: RepeatMode,
    next_id: u64,
    revision: u64,
}

impl Queue {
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
    fn bump(&mut self) {
        self.revision += 1;
    }
    fn index_of(&self, id: QueueEntryId) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            revision: self.revision,
            entries: self.entries.clone(),
            current: self.current,
            shuffled: self.original.is_some(),
            repeat: self.repeat,
        }
    }

    pub fn current(&self) -> Option<&QueueEntry> {
        self.current
            .and_then(|c| self.index_of(c))
            .map(|i| &self.entries[i])
    }

    pub fn append(&mut self, tracks: Vec<Track>) -> Vec<QueueEntryId> {
        let ids: Vec<_> = tracks
            .into_iter()
            .map(|track| {
                self.next_id += 1;
                let id = QueueEntryId(self.next_id);
                self.entries.push(QueueEntry { id, track });
                if let Some(o) = &mut self.original {
                    o.push(id);
                }
                id
            })
            .collect();
        if self.current.is_none() {
            self.current = ids.first().copied();
        }
        self.bump();
        ids
    }

    /// Insert right after the current entry ("play next").
    pub fn insert_next(&mut self, track: Track) -> QueueEntryId {
        self.next_id += 1;
        let id = QueueEntryId(self.next_id);
        let at = self
            .current
            .and_then(|c| self.index_of(c))
            .map_or(0, |i| i + 1);
        self.entries.insert(at, QueueEntry { id, track });
        if let Some(o) = &mut self.original {
            let at = self
                .current
                .and_then(|c| o.iter().position(|x| *x == c))
                .map_or(0, |i| i + 1);
            o.insert(at, id);
        }
        if self.current.is_none() {
            self.current = Some(id);
        }
        self.bump();
        id
    }

    pub fn remove(&mut self, id: QueueEntryId) -> Result<()> {
        let i = self
            .index_of(id)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        self.entries.remove(i);
        if let Some(o) = &mut self.original {
            o.retain(|x| *x != id);
        }
        if self.current == Some(id) {
            // Move to what was next, or the new last entry.
            self.current = self.entries.get(i).or(self.entries.last()).map(|e| e.id);
        }
        self.bump();
        Ok(())
    }

    pub fn move_entry(&mut self, id: QueueEntryId, to: usize) -> Result<()> {
        let i = self
            .index_of(id)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        let e = self.entries.remove(i);
        self.entries.insert(to.min(self.entries.len()), e);
        self.bump();
        Ok(())
    }

    pub fn set_current(&mut self, id: QueueEntryId) -> Result<()> {
        self.index_of(id)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        if self.current != Some(id) {
            self.current = Some(id);
            self.bump();
        }
        Ok(())
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat = mode;
        self.bump();
    }

    /// The entry after the current one, honouring repeat-all. Repeat-one is
    /// handled by the caller (it replays on `Ended`, but "next" still skips).
    pub fn peek_next(&self) -> Option<QueueEntryId> {
        let i = self.current.and_then(|c| self.index_of(c))?;
        match self.entries.get(i + 1) {
            Some(e) => Some(e.id),
            None if self.repeat == RepeatMode::All => self.entries.first().map(|e| e.id),
            None => None,
        }
    }

    pub fn peek_previous(&self) -> Option<QueueEntryId> {
        let i = self.current.and_then(|c| self.index_of(c))?;
        i.checked_sub(1).map(|p| self.entries[p].id)
    }

    /// Shuffle everything after the current entry. Deterministic for a seed,
    /// so a synced device can reproduce the same order.
    pub fn shuffle(&mut self, seed: u64) {
        if self.original.is_none() {
            self.original = Some(self.entries.iter().map(|e| e.id).collect());
        }
        let start = self
            .current
            .and_then(|c| self.index_of(c))
            .map_or(0, |i| i + 1);
        let tail = &mut self.entries[start..];
        let mut rng = seed | 1;
        for i in (1..tail.len()).rev() {
            // xorshift64: good enough for a queue, no extra dependency.
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            tail.swap(i, (rng % (i as u64 + 1)) as usize);
        }
        self.bump();
    }

    /// Restore the pre-shuffle order. Entries added while shuffled keep the
    /// position they were given in the original order.
    pub fn unshuffle(&mut self) {
        let Some(order) = self.original.take() else {
            return;
        };
        let mut by_id: std::collections::HashMap<_, _> =
            self.entries.drain(..).map(|e| (e.id, e)).collect();
        self.entries = order
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect();
        self.bump();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::TrackId;

    fn t(n: &str) -> Track {
        Track {
            id: format!("test:{n}").parse::<TrackId>().unwrap(),
            title: n.into(),
            artists: vec![],
            album: None,
            duration_ms: None,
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
    fn titles(q: &Queue) -> Vec<String> {
        q.snapshot()
            .entries
            .into_iter()
            .map(|e| e.track.title)
            .collect()
    }

    #[test]
    fn duplicates_have_distinct_entries() {
        let mut q = Queue::default();
        let ids = q.append(vec![t("a"), t("a")]);
        assert_ne!(ids[0], ids[1]);
        q.remove(ids[0]).unwrap();
        assert_eq!(titles(&q), ["a"]);
        assert_eq!(q.current().unwrap().id, ids[1]);
    }

    #[test]
    fn shuffle_keeps_current_and_unshuffle_restores() {
        let mut q = Queue::default();
        let ids = q.append((0..20).map(|i| t(&i.to_string())).collect());
        q.set_current(ids[3]).unwrap();
        let before = titles(&q);
        q.shuffle(42);
        let shuffled = titles(&q);
        assert_eq!(shuffled[..4], before[..4]);
        assert_ne!(shuffled, before);
        let added = q.append(vec![t("late")]);
        q.unshuffle();
        let mut expect = before.clone();
        expect.push("late".into());
        assert_eq!(titles(&q), expect);
        assert_eq!(q.current().unwrap().id, ids[3]);
        assert!(q.snapshot().entries.iter().any(|e| e.id == added[0]));
    }

    #[test]
    fn next_and_repeat() {
        let mut q = Queue::default();
        let ids = q.append(vec![t("a"), t("b")]);
        q.set_current(ids[1]).unwrap();
        assert_eq!(q.peek_next(), None);
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.peek_next(), Some(ids[0]));
        assert_eq!(q.peek_previous(), Some(ids[0]));
    }

    #[test]
    fn insert_next_goes_after_current() {
        let mut q = Queue::default();
        let ids = q.append(vec![t("a"), t("b")]);
        q.set_current(ids[0]).unwrap();
        q.insert_next(t("x"));
        assert_eq!(titles(&q), ["a", "x", "b"]);
    }
}
