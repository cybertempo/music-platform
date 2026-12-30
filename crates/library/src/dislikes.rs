//! Songs the listener dislikes. A song is liked or disliked, never both.

use music_core::{Result, Track, TrackId};
use rusqlite::params;

use crate::{Library, db, now_ms, put_track};

impl Library {
    /// Disliking takes a like away. The song also counts as blocked for suggestions
    /// ([`Library::block_filter`]).
    pub fn dislike(&self, track: &Track) -> Result<()> {
        self.write(|tx| {
            put_track(tx, track)?;
            tx.execute(
                "INSERT OR IGNORE INTO dislikes (track_id, disliked_at) VALUES (?1, ?2)",
                params![track.id.to_string(), now_ms()],
            )
            .map_err(db)?;
            tx.execute(
                "DELETE FROM likes WHERE track_id = ?1",
                [track.id.to_string()],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    pub fn undislike(&self, id: &TrackId) -> Result<()> {
        self.conn()
            .execute("DELETE FROM dislikes WHERE track_id = ?1", [id.to_string()])
            .map_err(db)?;
        Ok(())
    }

    /// Newest first.
    pub fn disliked(&self) -> Result<Vec<TrackId>> {
        let conn = self.conn();
        let mut st = conn
            .prepare("SELECT track_id FROM dislikes ORDER BY disliked_at DESC, rowid DESC")
            .map_err(db)?;
        let ids = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        ids.into_iter().map(|s| s.parse()).collect()
    }
}
