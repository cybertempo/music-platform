//! Liked songs. A like is stored for the entry the listener liked, and counts for every
//! other upload of the same recording (see [`crate::recordings`]). All stored likes are
//! kept, also when two are for the same recording: the list shows it once, and unliking
//! takes them all away.

use std::collections::HashSet;
use std::sync::Arc;

use music_core::{Result, Track, TrackId};
use rusqlite::params;

use crate::recordings::Recordings;
use crate::{Library, db, get_track, now_ms, put_track};

impl Library {
    pub fn like(&self, track: &Track) -> Result<()> {
        let mut same = Recordings::default();
        same.add(track);
        let mut disliked = vec![track.id.clone()];
        for id in self.disliked()? {
            if self.track(&id)?.is_some_and(|t| same.contain(&t)) {
                disliked.push(id);
            }
        }
        self.write(|tx| {
            put_track(tx, track)?;
            tx.execute(
                "INSERT OR IGNORE INTO likes (track_id, liked_at) VALUES (?1, ?2)",
                params![track.id.to_string(), now_ms()],
            )
            .map_err(db)?;
            for id in &disliked {
                tx.execute("DELETE FROM dislikes WHERE track_id = ?1", [id.to_string()])
                    .map_err(db)?;
            }
            Ok(())
        })?;
        self.likes_changed();
        Ok(())
    }

    /// Takes back every like for this recording.
    pub fn unlike(&self, id: &TrackId) -> Result<()> {
        let mut ids = match self.track(id)? {
            Some(t) => self.liked_songs()?.same_as(&t),
            None => vec![],
        };
        ids.push(id.clone());
        self.write(|tx| {
            for id in &ids {
                tx.execute("DELETE FROM likes WHERE track_id = ?1", [id.to_string()])
                    .map_err(db)?;
            }
            Ok(())
        })?;
        self.likes_changed();
        Ok(())
    }

    /// Whether the song is liked, as this entry or as another of the same recording.
    pub fn is_liked(&self, id: &TrackId) -> Result<bool> {
        let liked = self.liked_songs()?;
        if liked.has(id) {
            return Ok(true);
        }
        Ok(self.track(id)?.is_some_and(|t| liked.contain(&t)))
    }

    /// Those of `tracks` that are liked, as this entry or as another of the same recording.
    pub fn liked_among(&self, tracks: &[Track]) -> Result<Vec<TrackId>> {
        let liked = self.liked_songs()?;
        if liked.is_empty() {
            return Ok(vec![]);
        }
        let mine = tracks.iter().filter(|t| liked.contain(t));
        Ok(mine.map(|t| t.id.clone()).collect())
    }

    /// Newest first, every recording once: as the entry saved on this device if there is
    /// one, so it plays offline.
    pub fn liked(&self) -> Result<Vec<TrackId>> {
        let saved: HashSet<TrackId> = self
            .ids("SELECT track_id FROM downloads WHERE state = 'ready'")?
            .into_iter()
            .collect();
        Ok(self.liked_songs()?.once(|id| saved.contains(id)))
    }

    pub(crate) fn liked_songs(&self) -> Result<Arc<Recordings>> {
        let mut kept = self.liked.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(liked) = &*kept {
            return Ok(liked.clone());
        }
        let ids = self.ids("SELECT track_id FROM likes ORDER BY liked_at DESC, rowid DESC")?;
        let mut liked = Recordings::default();
        let conn = self.conn();
        for id in ids {
            match get_track(&conn, &id)? {
                Some(t) => liked.add(&t),
                None => liked.add_id(id),
            }
        }
        drop(conn);
        let liked = Arc::new(liked);
        *kept = Some(liked.clone());
        Ok(liked)
    }

    /// Call after the change is stored, without holding the connection.
    pub(crate) fn likes_changed(&self) {
        *self.liked.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Like [`Library::likes_changed`], after storing details of `tracks`.
    pub(crate) fn liked_details_changed(&self, tracks: &[Track]) {
        let mut kept = self.liked.lock().unwrap_or_else(|e| e.into_inner());
        if (kept.as_ref()).is_some_and(|k| tracks.iter().any(|t| k.has(&t.id))) {
            *kept = None;
        }
    }
}
