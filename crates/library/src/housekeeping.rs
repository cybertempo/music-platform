//! Keeps the database from growing for as long as the app is used.
//!
//! Everything the listener chose or played stays. The rest is only a copy of what the
//! sources know (songs seen in searches and on Home, looked-up lyrics, credits and artist
//! pages), so the oldest copies go once there are too many; they are fetched again when
//! needed. SQLite reuses the freed space, so the file stops growing without a rewrite.

use music_core::Result;
use rusqlite::params;

use crate::{Library, db};

/// Songs seen but never played, liked, saved or put in a playlist.
pub const MAX_SEEN_TRACKS: u32 = 20_000;
/// Lyrics, and also credits, of songs that aren't liked, saved or in a playlist.
pub const MAX_LOOKUPS: u32 = 5_000;
/// Artist pages are much larger (200 KB on average), and out of date after a day.
pub const MAX_ARTIST_PAGES: u32 = 100;

/// Songs the listener keeps.
const KEPT: &str = "SELECT track_id FROM likes
    UNION SELECT track_id FROM playlist_entries
    UNION SELECT track_id FROM downloads
    UNION SELECT track_id FROM pins
    UNION SELECT j.value FROM followed_playlists f, json_each(f.tracks) j";

impl Library {
    /// Removes the oldest copies beyond the limits above. Returns how many rows went.
    pub fn tidy(&self) -> Result<usize> {
        self.tidy_to(MAX_SEEN_TRACKS, MAX_LOOKUPS, MAX_ARTIST_PAGES)
    }

    fn tidy_to(&self, seen: u32, lookups: u32, artist_pages: u32) -> Result<usize> {
        self.write(|tx| {
            let mut gone = tx
                .execute(
                    &format!(
                        "DELETE FROM tracks WHERE rowid IN (
                             SELECT rowid FROM tracks WHERE id NOT IN (
                                 {KEPT}
                                 UNION SELECT track_id FROM history
                                 UNION SELECT track_id FROM dislikes
                                 UNION SELECT target FROM blocks WHERE kind = 'track'
                             )
                             ORDER BY updated_at DESC, rowid DESC LIMIT -1 OFFSET ?1)"
                    ),
                    [seen],
                )
                .map_err(db)?;
            for (kind, max) in [
                ("lyrics", lookups),
                ("credits", lookups),
                ("artist_page", artist_pages),
            ] {
                gone += tx
                    .execute(
                        &format!(
                            "DELETE FROM enrichment WHERE rowid IN (
                                 SELECT rowid FROM enrichment
                                 WHERE kind = ?1 AND key NOT IN ({KEPT})
                                 ORDER BY fetched_at DESC, rowid DESC LIMIT -1 OFFSET ?2)"
                        ),
                        params![kind, max],
                    )
                    .map_err(db)?;
            }
            Ok(gone)
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{BlockTarget, ListenEvent, PinReason};
    use music_core::{Playlist, Track, TrackId};

    fn song(n: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
            "duration_ms": null, "track_number": null, "disc_number": null, "year": null,
            "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
        }))
        .unwrap()
    }

    fn id(n: &str) -> TrackId {
        song(n).id
    }

    #[test]
    fn only_the_oldest_copies_nobody_chose_go() {
        let lib = Library::open_in_memory("d").unwrap();
        let chosen = [
            "liked", "listed", "pinned", "followed", "played", "disliked", "blocked",
        ];
        for n in chosen.iter().chain(&["old", "older", "new"]) {
            lib.upsert_tracks(&[song(n)]).unwrap();
            for kind in ["lyrics", "credits"] {
                lib.set_enrichment(kind, &id(n).to_string(), Some(&n))
                    .unwrap();
            }
        }
        lib.like(&song("liked")).unwrap();
        let p = lib.create_playlist("p").unwrap();
        lib.add_to_playlist(&p, &[song("listed")], 0).unwrap();
        lib.pin(&song("pinned"), &PinReason::Manual).unwrap();
        let online: Playlist = serde_json::from_value(serde_json::json!({
            "id": "fake:PL", "title": "p", "description": null, "owner": null,
            "artwork": [], "track_count": null
        }))
        .unwrap();
        lib.follow_playlist(&online, &[song("followed")]).unwrap();
        lib.record_listen(&ListenEvent {
            track: id("played"),
            played_at: 1,
            played_ms: 1,
            manual: true,
            device: "d".into(),
        })
        .unwrap();
        lib.dislike(&song("disliked")).unwrap();
        lib.block(BlockTarget::Track(id("blocked"))).unwrap();
        for n in ["a1", "a2", "a3"] {
            lib.set_enrichment("artist_page", n, Some(&n)).unwrap();
        }
        lib.upsert_tracks(&[song("new")]).unwrap();
        lib.set_enrichment("lyrics", "fake:new", Some(&"new"))
            .unwrap();
        // The times decide, not the order the rows were made in.
        lib.conn()
            .execute_batch(
                "UPDATE tracks SET updated_at = 1; UPDATE tracks SET updated_at = 9 WHERE id = 'fake:new';
                 UPDATE enrichment SET fetched_at = 1;
                 UPDATE enrichment SET fetched_at = 9 WHERE key IN ('fake:new', 'a1')",
            )
            .unwrap();

        assert_eq!(lib.tidy().unwrap(), 0, "far below the limits");
        lib.tidy_to(1, 1, 1).unwrap();

        for n in chosen.iter().chain(&["new"]) {
            assert!(lib.track(&id(n)).unwrap().is_some(), "{n} stays");
        }
        for n in ["old", "older"] {
            assert!(lib.track(&id(n)).unwrap().is_none(), "{n} goes");
        }
        let has = |kind: &str, key: &str| lib.enrichment::<String>(kind, key).unwrap().is_some();
        for n in ["liked", "listed", "pinned", "followed", "new"] {
            assert!(has("lyrics", &format!("fake:{n}")), "{n}'s lyrics stay");
        }
        assert!(!has("lyrics", "fake:old"));
        assert!(!has("lyrics", "fake:played"), "looked up again if needed");
        assert!(has("credits", "fake:liked"));
        assert!(has("artist_page", "a1") && !has("artist_page", "a2"));
    }
}
