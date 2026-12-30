//! Online playlists kept in the library. They stay the source's: the app shows their
//! latest songs, and the copy stored here serves when the source can't be reached.

use music_core::{Error, Playlist, PlaylistId, Result, Track, TrackId};
use rusqlite::{OptionalExtension, params};

use crate::{Library, db, json, now_ms, parse, put_track};

/// A followed playlist as it was last seen. Songs whose details are gone are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct FollowedPlaylist {
    pub playlist: Playlist,
    pub tracks: Vec<Track>,
}

impl Library {
    /// Keeps `playlist` in the library. Following it again updates the stored copy.
    pub fn follow_playlist(&self, playlist: &Playlist, tracks: &[Track]) -> Result<()> {
        let ids: Vec<&TrackId> = tracks.iter().map(|t| &t.id).collect();
        self.write(|tx| {
            for t in tracks {
                put_track(tx, t)?;
            }
            tx.execute(
                "INSERT INTO followed_playlists (id, json, tracks, followed_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET json = ?2, tracks = ?3",
                params![
                    playlist.id.to_string(),
                    json(playlist)?,
                    json(&ids)?,
                    now_ms()
                ],
            )
            .map_err(db)?;
            Ok(())
        })?;
        self.liked_details_changed(tracks);
        Ok(())
    }

    pub fn unfollow_playlist(&self, id: &PlaylistId) -> Result<()> {
        let n = self
            .conn()
            .execute(
                "DELETE FROM followed_playlists WHERE id = ?1",
                [id.to_string()],
            )
            .map_err(db)?;
        if n == 0 {
            return Err(Error::not_found("playlist"));
        }
        Ok(())
    }

    /// Oldest first.
    pub fn followed_playlists(&self) -> Result<Vec<PlaylistId>> {
        let conn = self.conn();
        let mut st = conn
            .prepare("SELECT id FROM followed_playlists ORDER BY followed_at, rowid")
            .map_err(db)?;
        let ids = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        ids.into_iter().map(|s| s.parse()).collect()
    }

    pub fn followed_playlist(&self, id: &PlaylistId) -> Result<Option<FollowedPlaylist>> {
        let row: Option<(String, String)> = self
            .conn()
            .query_row(
                "SELECT json, tracks FROM followed_playlists WHERE id = ?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?;
        let Some((playlist, ids)) = row else {
            return Ok(None);
        };
        let ids: Vec<TrackId> = parse(&ids)?;
        let mut tracks = Vec::with_capacity(ids.len());
        for id in &ids {
            tracks.extend(self.track(id)?);
        }
        Ok(Some(FollowedPlaylist {
            playlist: parse(&playlist)?,
            tracks,
        }))
    }
}
