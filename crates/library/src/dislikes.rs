//! Songs the listener dislikes. A song is liked or disliked, never both.

use music_core::{Result, Track, TrackId};
use rusqlite::params;

use crate::{Library, db, now_ms, put_track};

impl Library {
    /// Disliking takes a like away, also one for another upload of the recording. The song may still be suggested, only less often: that
    /// is up to the engine. Blocking it is what rules it out.
    pub fn dislike(&self, track: &Track) -> Result<()> {
        let mut liked = self.liked_songs()?.same_as(track);
        liked.push(track.id.clone());
        self.write(|tx| {
            put_track(tx, track)?;
            tx.execute(
                "INSERT OR IGNORE INTO dislikes (track_id, disliked_at) VALUES (?1, ?2)",
                params![track.id.to_string(), now_ms()],
            )
            .map_err(db)?;
            for id in &liked {
                tx.execute("DELETE FROM likes WHERE track_id = ?1", [id.to_string()])
                    .map_err(db)?;
            }
            Ok(())
        })?;
        self.likes_changed();
        Ok(())
    }

    pub fn undislike(&self, id: &TrackId) -> Result<()> {
        self.conn()
            .execute("DELETE FROM dislikes WHERE track_id = ?1", [id.to_string()])
            .map_err(db)?;
        Ok(())
    }

    /// Newest first.
    pub fn disliked(&self) -> Result<Vec<TrackId>> {
        let all = self.disliked_since()?;
        Ok(all.into_iter().map(|(id, _)| id).collect())
    }

    /// Newest first, with when it was, in milliseconds since 1970.
    pub fn disliked_since(&self) -> Result<Vec<(TrackId, i64)>> {
        let conn = self.conn();
        let mut st = conn
            .prepare(
                "SELECT track_id, disliked_at FROM dislikes ORDER BY disliked_at DESC, rowid DESC",
            )
            .map_err(db)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        rows.into_iter()
            .map(|(id, at)| Ok((id.parse()?, at)))
            .collect()
    }
}
