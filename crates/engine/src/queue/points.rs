//! What the listener adds from a song's menu in the queue: songs right after it, a point
//! where the queue stops or loops, and playlists that follow when the queue runs out.
//! None of these remove anything from the queue.

use music_core::{Error, Playlist, QueueEntryId, Result, Track};
use serde::{Deserialize, Serialize};

use super::{EntryOrigin, Queue, RepeatMode};

/// Most playlists that can wait behind the queue.
pub const MAX_LINKED_PLAYLISTS: usize = 100;

/// Where the queue turns instead of playing on. There is one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuePoint {
    /// Playback stops when this entry ends. The next Play goes on with the entry after it.
    StopAfter(QueueEntryId),
    /// The queue plays from its first entry up to this one, over and over.
    LoopTo(QueueEntryId),
}

impl QueuePoint {
    pub fn entry(self) -> QueueEntryId {
        match self {
            Self::StopAfter(e) | Self::LoopTo(e) => e,
        }
    }

    fn at(self, e: QueueEntryId) -> Self {
        match self {
            Self::StopAfter(_) => Self::StopAfter(e),
            Self::LoopTo(_) => Self::LoopTo(e),
        }
    }
}

/// A playlist that plays after the queue's own songs. Its songs are loaded shortly
/// before they are needed, so a long chain costs nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkedPlaylist {
    pub id: u64,
    pub playlist: Playlist,
    /// Linked while a moment was on. Its songs belong to that moment, whenever they load.
    #[serde(default)]
    pub in_moment: bool,
}

impl Queue {
    // ---- songs after an entry ----------------------------------------------------

    /// Adds `tracks` right after `entry`, in order.
    pub fn insert_after(
        &mut self,
        expected: Option<u64>,
        entry: QueueEntryId,
        tracks: Vec<Track>,
    ) -> Result<Vec<QueueEntryId>> {
        self.check(expected)?;
        let at = self
            .index_of(entry)
            .ok_or_else(|| Error::not_found("queue entry"))?;
        let new = tracks
            .into_iter()
            .map(|t| self.new_entry(t, EntryOrigin::Manual, None))
            .collect();
        let ids = self.insert_entries(at + 1, new);
        self.bump();
        Ok(ids)
    }

    // ---- stop or loop at an entry ------------------------------------------------

    pub fn point(&self) -> Option<QueuePoint> {
        self.point
    }

    /// Sets the point, replacing any other, or takes it away. An entry that has already
    /// played can't be one, except for a stop while the whole queue repeats.
    pub fn set_point(&mut self, expected: Option<u64>, point: Option<QueuePoint>) -> Result<()> {
        self.check(expected)?;
        if let Some(p) = point {
            self.index_of(p.entry())
                .ok_or_else(|| Error::not_found("queue entry"))?;
            if !self.reaches(p) {
                return Err(Error::invalid("the queue is already past this song"));
            }
            self.passing.retain(|e| *e != p.entry());
        }
        self.point = point;
        self.bump();
        Ok(())
    }

    /// Whether playback stops once the current entry ends.
    pub fn stops_here(&self) -> bool {
        self.current.is_some() && self.point == self.current.map(QueuePoint::StopAfter)
    }

    pub(super) fn loops_here(&self) -> bool {
        self.current.is_some() && self.point == self.current.map(QueuePoint::LoopTo)
    }

    pub(super) fn loops(&self) -> bool {
        matches!(self.point, Some(QueuePoint::LoopTo(_)))
    }

    fn reaches(&self, p: QueuePoint) -> bool {
        match (self.index_of(p.entry()), self.current_index()) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(at), Some(now)) => {
                at >= now
                    || (matches!(p, QueuePoint::StopAfter(_)) && self.repeat == RepeatMode::All)
            }
        }
    }

    /// Forgets a point the queue can no longer reach: the listener went past it.
    pub(super) fn settle_point(&mut self) {
        if self.point.is_some_and(|p| !self.reaches(p)) {
            self.point = None;
        }
    }

    /// Before entries leave the queue: a point on one of them moves to the entry before,
    /// so the music still stops or loops at the same place.
    pub(super) fn save_point_from(&mut self, leaving: &[QueueEntryId]) {
        let Some(p) = self.point.filter(|p| leaving.contains(&p.entry())) else {
            return;
        };
        let before = self.index_of(p.entry()).and_then(|i| {
            self.entries[..i]
                .iter()
                .rev()
                .find(|e| !leaving.contains(&e.id))
        });
        self.point = before.map(|e| p.at(e.id));
    }

    // ---- playlists behind the queue ----------------------------------------------

    pub fn linked_playlists(&self) -> &[LinkedPlaylist] {
        &self.linked
    }

    /// Plays `playlist` after the queue and the playlists already linked.
    pub fn link_playlist(&mut self, expected: Option<u64>, playlist: Playlist) -> Result<u64> {
        self.check(expected)?;
        if self.linked.len() >= MAX_LINKED_PLAYLISTS {
            return Err(Error::invalid("too many playlists are linked"));
        }
        self.next_link_id += 1;
        let id = self.next_link_id;
        self.linked.push(LinkedPlaylist {
            id,
            playlist,
            in_moment: self.in_moment,
        });
        self.bump();
        Ok(id)
    }

    pub fn unlink_playlist(&mut self, expected: Option<u64>, id: u64) -> Result<()> {
        self.check(expected)?;
        let at = self.linked_index(id)?;
        self.linked.remove(at);
        self.bump();
        Ok(())
    }

    /// Moves a linked playlist so it ends up at index `to` among them.
    pub fn move_linked_playlist(
        &mut self,
        expected: Option<u64>,
        id: u64,
        to: usize,
    ) -> Result<()> {
        self.check(expected)?;
        let l = self.linked.remove(self.linked_index(id)?);
        self.linked.insert(to.min(self.linked.len()), l);
        self.bump();
        Ok(())
    }

    fn linked_index(&self, id: u64) -> Result<usize> {
        self.linked
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| Error::not_found("linked playlist"))
    }

    /// Whether the next linked playlist should be loaded: fewer than `low_water` of the
    /// listener's own entries are left. Suggestions don't count, because a linked
    /// playlist goes ahead of them.
    pub fn wants_linked(&self, low_water: usize) -> bool {
        let left = self
            .current_index()
            .map_or(0, |i| self.manual_insert_index() - i - 1);
        !self.linked.is_empty() && !self.loops() && left < low_water
    }

    /// Replaces the linked playlist `id` with its songs. False if it is gone.
    pub fn load_linked(&mut self, id: u64, tracks: Vec<Track>) -> bool {
        let Ok(at) = self.linked_index(id) else {
            return false;
        };
        let link = self.linked.remove(at);
        let now = std::mem::replace(&mut self.in_moment, link.in_moment);
        self.append(tracks);
        self.in_moment = now;
        true
    }

    /// Takes every linked playlist out, to put them back with [`Queue::relink`].
    pub(crate) fn take_linked(&mut self) -> Vec<LinkedPlaylist> {
        std::mem::take(&mut self.linked)
    }

    /// Puts linked playlists back, ahead of any added since.
    pub(crate) fn relink(&mut self, mut linked: Vec<LinkedPlaylist>) {
        linked.append(&mut self.linked);
        self.linked = linked;
    }

    // ---- suggestions the listener turned down --------------------------------------

    /// Removes upcoming songs that the queue went on with by itself (radio, the fallback
    /// playlist) and that `unwanted` matches. What the listener queued or
    /// pinned stays, and so does the entry that is playing.
    pub fn drop_suggestions(&mut self, unwanted: impl Fn(&Track) -> bool) {
        let next = self.current_index().map_or(0, |i| i + 1);
        let drop: Vec<QueueEntryId> = self.entries[next..]
            .iter()
            .filter(|e| e.origin.is_automatic() && !e.pinned && unwanted(&e.track))
            .map(|e| e.id)
            .collect();
        if !drop.is_empty() {
            self.drop_ids(&drop);
            self.bump();
        }
    }
}
