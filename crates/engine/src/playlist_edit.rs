//! Editing the songs of a playlist the listener made: the same moves, groups and undo as in
//! the queue, done by the queue planner on a copy without a current song.

use std::collections::{HashMap, HashSet};

use music_core::{Error, Feature, PlaylistId, QueueEntryId, Result, Track, TrackId};
use music_library::{LIBRARY_SOURCE, LibraryPlaylist, PlaylistChange, PlaylistEntryId};
use serde::{Deserialize, Serialize};

use crate::queue::{Queue, QueueGroup, Undo};
use crate::{Engine, lock};

/// Stored beside a playlist.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Layout {
    groups: Vec<QueueGroup>,
    last_id: u64,
}

/// Songs that stay together in a playlist, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistGroup {
    pub id: u64,
    pub name: Option<String>,
    pub entries: Vec<PlaylistEntryId>,
}

/// A group on its way into the queue.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupSongs {
    pub name: Option<String>,
    pub tracks: Vec<TrackId>,
}

/// The last edit of a playlist, for undoing it.
pub(crate) struct LastEdit {
    playlist: PlaylistId,
    undo: Undo,
}

fn entry(e: PlaylistEntryId) -> QueueEntryId {
    // Row IDs count up from one.
    QueueEntryId(e.0.unsigned_abs())
}

fn row(e: QueueEntryId) -> PlaylistEntryId {
    PlaylistEntryId(e.0.cast_signed())
}

impl Engine {
    /// Edits a playlist as if it were a queue. `edit` is one planner edit; its revision
    /// check is done here.
    pub fn edit_playlist<T>(
        &self,
        id: &PlaylistId,
        expected: u64,
        edit: impl FnOnce(&mut Queue) -> Result<T>,
    ) -> Result<T> {
        let lib = self.playlist_library()?;
        if id.source().as_str() != LIBRARY_SOURCE {
            return Err(Error::invalid("only your own playlists can be changed"));
        }
        // One edit at a time, or two could undo each other's.
        let mut last = lock(&self.inner.playlist_edit);
        let stored = lib.playlist(id)?;
        if stored.summary.revision != expected {
            return Err(Error::StaleRevision {
                current: stored.summary.revision,
            });
        }
        let mut q = self.arranged(&stored);
        let before: HashSet<_> = q.entry_ids().collect();
        q.undo = (last.take_if(|l| l.playlist == *id)).map(|l| l.undo);
        let out = edit(&mut q);
        let undo = q.undo.take();
        if out.is_ok() {
            let order: Vec<_> = q.entry_ids().collect();
            let after: HashSet<_> = order.iter().copied().collect();
            let restored = (q.snapshot().entries.into_iter())
                .filter(|e| !before.contains(&e.id))
                .map(|e| (row(e.id), e.track.id))
                .collect();
            let change = PlaylistChange {
                removed: before.difference(&after).copied().map(row).collect(),
                restored,
                order: order.into_iter().map(row).collect(),
            };
            lib.arrange_playlist(id, expected, &change, |renamed| {
                let renamed = (renamed.iter())
                    .map(|(old, new)| (entry(*old), entry(*new)))
                    .collect();
                Ok(layout_of(&q, &renamed))
            })?;
        }
        if let Some(undo) = undo {
            *last = Some(LastEdit {
                playlist: id.clone(),
                undo,
            });
        }
        out
    }

    /// The stored playlist as a queue, with its groups.
    fn arranged(&self, p: &LibraryPlaylist) -> Queue {
        let layout: Layout = (self.library().playlist_layout(&p.summary.id))
            .inspect_err(|e| tracing::warn!(error = %e, "a playlist's groups are unreadable"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let songs: Vec<(QueueEntryId, Track)> = (p.entries.iter())
            .filter_map(|(id, _, track)| Some((entry(*id), track.clone()?)))
            .collect();
        Queue::arranged(songs, layout.groups, layout.last_id)
    }

    pub(crate) fn groups_of(&self, p: &LibraryPlaylist) -> Vec<PlaylistGroup> {
        if !self.has(Feature::QueueGroups) {
            return Vec::new();
        }
        let q = self.arranged(p);
        (q.groups().iter())
            .map(|g| PlaylistGroup {
                id: g.id,
                name: g.name.clone(),
                entries: g.entries.iter().copied().map(row).collect(),
            })
            .collect()
    }

    /// The groups of a playlist, to be made in the queue too. None for one that isn't the
    /// listener's own; songs play without them if they can't be read.
    pub fn group_songs(&self, id: &PlaylistId) -> Vec<GroupSongs> {
        if id.source().as_str() != LIBRARY_SOURCE {
            return Vec::new();
        }
        let read = || -> Result<Vec<GroupSongs>> {
            let p = self.playlist_library()?.playlist(id)?;
            let songs: HashMap<_, _> = p.entries.iter().map(|(e, t, _)| (*e, t)).collect();
            Ok((self.groups_of(&p).into_iter())
                .map(|g| GroupSongs {
                    name: g.name,
                    tracks: (g.entries.iter())
                        .filter_map(|e| songs.get(e).copied().cloned())
                        .collect(),
                })
                .collect())
        };
        read().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "couldn't read a playlist's groups");
            Vec::new()
        })
    }

    /// Groups the songs of a playlist that was just put in the queue as they are there.
    pub fn group_like_playlist(&self, id: &PlaylistId) -> Result<()> {
        let groups = self.group_songs(id);
        if groups.is_empty() {
            return Ok(());
        }
        self.edit_queue(|q| {
            q.adopt_groups(None, &groups);
            Ok(())
        })
    }

    /// After a playlist was copied: the copy gets the same groups.
    pub(crate) fn copy_groups(&self, from: &PlaylistId, to: &PlaylistId) -> Result<()> {
        let lib = self.library();
        let (old, new) = (lib.playlist(from)?, lib.playlist(to)?);
        let ids = |p: &LibraryPlaylist| p.entries.iter().map(|e| entry(e.0)).collect::<Vec<_>>();
        let renamed = ids(&old).into_iter().zip(ids(&new)).collect();
        lib.set_playlist_layout(to, layout_of(&self.arranged(&old), &renamed))
    }
}

fn layout_of(q: &Queue, renamed: &HashMap<QueueEntryId, QueueEntryId>) -> Option<Layout> {
    let groups: Vec<_> = q.groups().iter().map(|g| g.renamed(renamed)).collect();
    (!groups.is_empty()).then(|| Layout {
        groups,
        last_id: q.last_group_id(),
    })
}
