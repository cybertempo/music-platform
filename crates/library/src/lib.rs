//! # music-library
//!
//! The on-device library: cached track metadata, likes, blocks, your playlists,
//! downloads and the pins that keep them, offline extras, the listening log and
//! settings. One SQLite file per user profile, owned by the engine.
//!
//! Calls are synchronous and short; the engine runs them off its async workers.
//! Every write that the UI can race (playlist edits) takes an expected revision and
//! fails with [`Error::StaleRevision`] instead of guessing.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod dislikes;
mod followed;
mod likes;
mod recordings;
mod schema;
mod versions;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use music_core::{ArtistId, Error, PlaylistId, Result, Track, TrackId};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use recordings::Recordings;

pub use followed::FollowedPlaylist;
pub use schema::LATEST as SCHEMA_VERSION;

/// Source ID of playlists made in this app.
pub const LIBRARY_SOURCE: &str = "library";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn db(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::QueryReturnedNoRows => Error::not_found("row"),
        other => Error::internal(format!("library database: {other}")),
    }
}

fn json<T: Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| Error::internal(e.to_string()))
}

fn parse<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|e| Error::internal(format!("stored value: {e}")))
}

// ---- public types ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlockId(pub i64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockTarget {
    Artist(ArtistId),
    Track(TrackId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: BlockId,
    pub target: BlockTarget,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PlaylistEntryId(pub i64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: PlaylistId,
    pub title: String,
    pub description: String,
    pub revision: u64,
    pub track_count: u32,
    pub saved: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPlaylist {
    pub summary: PlaylistSummary,
    /// In order. A track missing from the track cache comes back as `None`.
    pub entries: Vec<(PlaylistEntryId, TrackId, Option<Track>)>,
}

/// What [`Library::arrange_playlist`] does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistChange {
    pub removed: Vec<PlaylistEntryId>,
    pub restored: Vec<(PlaylistEntryId, TrackId)>,
    pub order: Vec<PlaylistEntryId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinReason {
    Manual,
    Playlist(PlaylistId),
    Automatic,
}

impl PinReason {
    fn parts(&self) -> (&'static str, String) {
        match self {
            PinReason::Manual => ("manual", String::new()),
            PinReason::Playlist(p) => ("playlist", p.to_string()),
            PinReason::Automatic => ("automatic", String::new()),
        }
    }
    fn from_parts(kind: &str, r: &str) -> Result<Self> {
        Ok(match kind {
            "manual" => PinReason::Manual,
            "automatic" => PinReason::Automatic,
            "playlist" => PinReason::Playlist(r.parse()?),
            other => return Err(Error::internal(format!("pin kind {other}"))),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadState {
    Queued,
    Partial,
    Ready,
    Failed,
}

impl DownloadState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Partial => "partial",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
    fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "queued" => Self::Queued,
            "partial" => Self::Partial,
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            other => return Err(Error::internal(format!("download state {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub track: TrackId,
    pub state: DownloadState,
    pub path: Option<String>,
    pub bytes: u64,
    pub format: Option<String>,
    pub failure: Option<String>,
    /// Set when the file was checked against its expected identity.
    pub verified_at: Option<i64>,
    pub pins: Vec<PinReason>,
}

/// What the download manager reports; pins are managed separately.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadUpdate {
    pub state: DownloadState,
    pub path: Option<String>,
    pub bytes: u64,
    pub format: Option<String>,
    pub failure: Option<String>,
    pub verified: bool,
}

/// Extras saved with a song (design decision: all on by default, audio never waits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExtraKind {
    Artwork,
    Lyrics,
    Metadata,
    Analysis,
    RadioFeatures,
    ArtistAlbumInfo,
}

impl ExtraKind {
    pub const ALL: [ExtraKind; 6] = [
        Self::Artwork,
        Self::Lyrics,
        Self::Metadata,
        Self::Analysis,
        Self::RadioFeatures,
        Self::ArtistAlbumInfo,
    ];
    fn as_str(self) -> &'static str {
        match self {
            Self::Artwork => "artwork",
            Self::Lyrics => "lyrics",
            Self::Metadata => "metadata",
            Self::Analysis => "analysis",
            Self::RadioFeatures => "radio_features",
            Self::ArtistAlbumInfo => "artist_album_info",
        }
    }
    fn parse(s: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| Error::internal(format!("extra kind {s}")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtraState {
    Ready { bytes: u64 },
    Missing { reason: String },
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenEvent {
    pub track: TrackId,
    pub played_at: i64,
    pub played_ms: u64,
    /// The listener picked it, as opposed to autoplay or radio.
    pub manual: bool,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub event: ListenEvent,
}

// ---- the library ----------------------------------------------------------------

pub struct Library {
    conn: Mutex<Connection>,
    /// The liked songs, until a like or their details change. Locked before `conn`.
    liked: Mutex<Option<Arc<Recordings>>>,
    /// Makes new playlist IDs unique across this user's devices.
    device: String,
}

impl Library {
    /// Opens (creating if needed) and migrates the library at `path`. Refuses a file
    /// written by a newer app version instead of damaging it.
    pub fn open(path: &Path, device: &str) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path).map_err(db)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(db)?;
        backup_before_upgrade(&conn, path)?;
        Self::init(conn, device)
    }

    pub fn open_in_memory(device: &str) -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(db)?, device)
    }

    fn init(mut conn: Connection, device: &str) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true).map_err(db)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(db)?;
        migrate(&mut conn)?;
        let device: String = device
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(32)
            .collect();
        if device.is_empty() {
            return Err(Error::invalid("device id needed for playlist ids"));
        }
        Ok(Self {
            conn: Mutex::new(conn),
            liked: Mutex::new(None),
            device: device.to_ascii_lowercase(),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let out = f(&tx)?;
        tx.commit().map_err(db)?;
        Ok(out)
    }

    pub fn schema_version(&self) -> Result<u32> {
        user_version(&self.conn())
    }

    // ---- tracks -------------------------------------------------------------------

    /// Stores what a source said about a track, so playlists, downloads and history
    /// render offline.
    pub fn upsert_tracks(&self, tracks: &[Track]) -> Result<()> {
        self.write(|tx| {
            for t in tracks {
                put_track(tx, t)?;
            }
            Ok(())
        })?;
        self.liked_details_changed(tracks);
        Ok(())
    }

    pub fn track(&self, id: &TrackId) -> Result<Option<Track>> {
        get_track(&self.conn(), id)
    }

    // ---- blocks (automatic suggestions only) ---------------------------------------

    /// Blocking twice returns the existing block.
    pub fn block(&self, target: BlockTarget) -> Result<BlockId> {
        let (kind, value) = match &target {
            BlockTarget::Artist(a) => ("artist", a.to_string()),
            BlockTarget::Track(t) => ("track", t.to_string()),
        };
        self.write(|tx| {
            tx.execute(
                "INSERT OR IGNORE INTO blocks (kind, target, created_at) VALUES (?1, ?2, ?3)",
                params![kind, value, now_ms()],
            )
            .map_err(db)?;
            tx.query_row(
                "SELECT id FROM blocks WHERE kind = ?1 AND target = ?2",
                params![kind, value],
                |r| r.get(0),
            )
            .map(BlockId)
            .map_err(db)
        })
    }

    pub fn unblock(&self, id: BlockId) -> Result<()> {
        let n = self
            .conn()
            .execute("DELETE FROM blocks WHERE id = ?1", [id.0])
            .map_err(db)?;
        if n == 0 {
            return Err(Error::not_found("block"));
        }
        Ok(())
    }

    pub fn blocks(&self) -> Result<Vec<Block>> {
        let conn = self.conn();
        let mut st = conn
            .prepare("SELECT id, kind, target, created_at FROM blocks ORDER BY created_at, id")
            .map_err(db)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        rows.into_iter()
            .map(|(id, kind, target, created_at)| {
                let target = match kind.as_str() {
                    "artist" => BlockTarget::Artist(target.parse()?),
                    _ => BlockTarget::Track(target.parse()?),
                };
                Ok(Block {
                    id: BlockId(id),
                    target,
                    created_at,
                })
            })
            .collect()
    }

    /// The blocks, as a snapshot for filtering many suggestions at once (radio pages).
    pub fn block_filter(&self) -> Result<BlockFilter> {
        let mut f = BlockFilter::default();
        for b in self.blocks()? {
            match b.target {
                BlockTarget::Artist(a) => f.artists.insert(a),
                BlockTarget::Track(t) => f.tracks.insert(t),
            };
        }
        for id in &f.tracks {
            if let Some(t) = self.track(id)? {
                f.versions.add(&t);
                f.unwanted.add(&t);
            }
        }
        f.liked = self.liked_songs()?;
        Ok(f)
    }

    // ---- playlists ----------------------------------------------------------------

    pub fn create_playlist(&self, title: &str) -> Result<PlaylistId> {
        let title = clean_title(title)?;
        self.write(|tx| {
            let now = now_ms();
            // Placeholder ID first, so the row ID can make the real one unique.
            tx.execute(
                "INSERT INTO playlists (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![format!("pending-{now}-{}", self.device), title, now],
            )
            .map_err(db)?;
            let row = tx.last_insert_rowid();
            let id: PlaylistId = format!("{LIBRARY_SOURCE}:{}-{row}", self.device).parse()?;
            tx.execute(
                "UPDATE playlists SET id = ?1 WHERE rowid = ?2",
                params![id.to_string(), row],
            )
            .map_err(db)?;
            Ok(id)
        })
    }

    pub fn rename_playlist(&self, id: &PlaylistId, title: &str) -> Result<()> {
        let title = clean_title(title)?;
        self.write(|tx| {
            live_playlist(tx, id)?;
            tx.execute(
                "UPDATE playlists SET title = ?2, updated_at = ?3 WHERE id = ?1",
                params![id.to_string(), title, now_ms()],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    pub fn set_playlist_description(&self, id: &PlaylistId, text: &str) -> Result<()> {
        self.write(|tx| {
            live_playlist(tx, id)?;
            tx.execute(
                "UPDATE playlists SET description = ?2, updated_at = ?3 WHERE id = ?1",
                params![id.to_string(), text.trim(), now_ms()],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    /// Hides the playlist and drops its offline pins; [`Library::undo_delete_playlist`]
    /// brings both back.
    pub fn delete_playlist(&self, id: &PlaylistId) -> Result<()> {
        self.write(|tx| {
            live_playlist(tx, id)?;
            tx.execute(
                "UPDATE playlists SET deleted_at = ?2 WHERE id = ?1",
                params![id.to_string(), now_ms()],
            )
            .map_err(db)?;
            tx.execute(
                "DELETE FROM pins WHERE kind = 'playlist' AND ref = ?1",
                [id.to_string()],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    pub fn undo_delete_playlist(&self, id: &PlaylistId) -> Result<()> {
        self.write(|tx| {
            let n = tx
                .execute(
                    "UPDATE playlists SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                    [id.to_string()],
                )
                .map_err(db)?;
            if n == 0 {
                return Err(Error::not_found("deleted playlist"));
            }
            if is_saved(tx, id)? {
                pin_playlist_entries(tx, id)?;
            }
            Ok(())
        })
    }

    /// Removes playlists deleted more than `older_than_ms` ago for good.
    pub fn purge_deleted_playlists(&self, older_than_ms: i64) -> Result<usize> {
        self.write(|tx| {
            let gone = tx
                .execute(
                    "DELETE FROM playlists WHERE deleted_at IS NOT NULL AND deleted_at < ?1",
                    [now_ms() - older_than_ms],
                )
                .map_err(db)?;
            tx.execute(
                "DELETE FROM settings WHERE key LIKE 'playlist_groups:%'
                 AND substr(key, 17) NOT IN (SELECT id FROM playlists)",
                [],
            )
            .map_err(db)?;
            Ok(gone)
        })
    }

    pub fn playlists(&self) -> Result<Vec<PlaylistSummary>> {
        let conn = self.conn();
        let mut st = conn
            .prepare("SELECT id FROM playlists WHERE deleted_at IS NULL ORDER BY created_at, rowid")
            .map_err(db)?;
        let ids = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        ids.iter().map(|s| summary(&conn, &s.parse()?)).collect()
    }

    pub fn playlist(&self, id: &PlaylistId) -> Result<LibraryPlaylist> {
        let conn = self.conn();
        let summary = summary(&conn, id)?;
        let mut st = conn
            .prepare(
                "SELECT e.entry_id, e.track_id, t.json FROM playlist_entries e
                 LEFT JOIN tracks t ON t.id = e.track_id
                 WHERE e.playlist_id = ?1 ORDER BY e.position",
            )
            .map_err(db)?;
        let rows = st
            .query_map([id.to_string()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        let entries = rows
            .into_iter()
            .map(|(e, t, j)| {
                Ok((
                    PlaylistEntryId(e),
                    t.parse()?,
                    j.as_deref().map(parse).transpose()?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(LibraryPlaylist { summary, entries })
    }

    /// Appends `tracks` and returns the new entry IDs and revision. Saved playlists pin
    /// the new tracks.
    pub fn add_to_playlist(
        &self,
        id: &PlaylistId,
        tracks: &[Track],
        expected: u64,
    ) -> Result<(Vec<PlaylistEntryId>, u64)> {
        self.write(|tx| {
            check_revision(tx, id, expected)?;
            let mut pos: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(position), -1) FROM playlist_entries WHERE playlist_id = ?1",
                    [id.to_string()],
                    |r| r.get(0),
                )
                .map_err(db)?;
            let saved = is_saved(tx, id)?;
            let mut out = Vec::with_capacity(tracks.len());
            for t in tracks {
                put_track(tx, t)?;
                pos += 1;
                tx.execute(
                    "INSERT INTO playlist_entries (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                    params![id.to_string(), t.id.to_string(), pos],
                )
                .map_err(db)?;
                out.push(PlaylistEntryId(tx.last_insert_rowid()));
                if saved {
                    put_pin(tx, &t.id, &PinReason::Playlist(id.clone()))?;
                }
            }
            Ok((out, bump(tx, id)?))
        })
        .inspect(|_| self.liked_details_changed(tracks))
    }

    /// Removes entries (one copy each, even when a track appears twice) and returns
    /// the new revision.
    pub fn remove_from_playlist(
        &self,
        id: &PlaylistId,
        entries: &[PlaylistEntryId],
        expected: u64,
    ) -> Result<u64> {
        self.write(|tx| {
            check_revision(tx, id, expected)?;
            remove_entries(tx, id, entries)?;
            renumber(tx, id)?;
            bump(tx, id)
        })
    }

    /// Changes which songs a playlist has and their order in one step, and returns the new
    /// revision. `restored` are removed entries that come back, if possible under their old
    /// IDs. Entries that `order` leaves out go to the end. `layout` is told which IDs had
    /// to change and says what to store beside the playlist.
    pub fn arrange_playlist<L: Serialize>(
        &self,
        id: &PlaylistId,
        expected: u64,
        change: &PlaylistChange,
        layout: impl FnOnce(&HashMap<PlaylistEntryId, PlaylistEntryId>) -> Result<Option<L>>,
    ) -> Result<u64> {
        self.write(|tx| {
            check_revision(tx, id, expected)?;
            remove_entries(tx, id, &change.removed)?;
            let saved = is_saved(tx, id)?;
            let mut renamed = HashMap::new();
            for (entry, track) in &change.restored {
                let row = params![entry.0, id.to_string(), track.to_string()];
                let kept = tx
                    .execute(
                        "INSERT OR IGNORE INTO playlist_entries (entry_id, playlist_id, track_id, position)
                         VALUES (?1, ?2, ?3, 0)",
                        row,
                    )
                    .map_err(db)?;
                if kept == 0 {
                    // Another playlist's song has that ID by now.
                    tx.execute(
                        "INSERT INTO playlist_entries (playlist_id, track_id, position) VALUES (?1, ?2, 0)",
                        params![id.to_string(), track.to_string()],
                    )
                    .map_err(db)?;
                    renamed.insert(*entry, PlaylistEntryId(tx.last_insert_rowid()));
                }
                if saved {
                    put_pin(tx, track, &PinReason::Playlist(id.clone()))?;
                }
            }
            let mut left = entry_order(tx, id)?;
            let mut order: Vec<i64> = (change.order.iter())
                .map(|e| renamed.get(e).unwrap_or(e).0)
                .collect();
            let known: HashSet<i64> = left.iter().copied().collect();
            order.retain(|e| known.contains(e));
            let placed: HashSet<i64> = order.iter().copied().collect();
            left.retain(|e| !placed.contains(e));
            order.append(&mut left);
            for (i, e) in order.iter().enumerate() {
                tx.execute(
                    "UPDATE playlist_entries SET position = ?1 WHERE entry_id = ?2",
                    params![i as i64, e],
                )
                .map_err(db)?;
            }
            put_layout(tx, id, layout(&renamed)?)?;
            bump(tx, id)
        })
    }

    /// What is stored beside a playlist, such as its groups.
    pub fn playlist_layout<L: DeserializeOwned>(&self, id: &PlaylistId) -> Result<Option<L>> {
        self.setting(&layout_key(id))
    }

    pub fn set_playlist_layout<L: Serialize>(
        &self,
        id: &PlaylistId,
        layout: Option<L>,
    ) -> Result<()> {
        self.write(|tx| put_layout(tx, id, layout))
    }

    /// Moves an entry so it ends up at index `to` (clamped), returning the new revision.
    pub fn move_playlist_entry(
        &self,
        id: &PlaylistId,
        entry: PlaylistEntryId,
        to: usize,
        expected: u64,
    ) -> Result<u64> {
        self.move_playlist_entries(id, &[entry], to, expected)
    }

    /// Moves entries next to each other, in the order given, so the first ends up at index
    /// `to` (clamped), counted without them. Returns the new revision.
    pub fn move_playlist_entries(
        &self,
        id: &PlaylistId,
        entries: &[PlaylistEntryId],
        to: usize,
        expected: u64,
    ) -> Result<u64> {
        let moved: HashSet<i64> = entries.iter().map(|e| e.0).collect();
        if entries.is_empty() || moved.len() != entries.len() {
            return Err(Error::invalid("each song must be named once"));
        }
        self.write(|tx| {
            check_revision(tx, id, expected)?;
            let mut order = entry_order(tx, id)?;
            let before = order.len();
            order.retain(|e| !moved.contains(e));
            if before - order.len() != entries.len() {
                return Err(Error::not_found("playlist entry"));
            }
            let to = to.min(order.len());
            order.splice(to..to, entries.iter().map(|e| e.0));
            for (i, e) in order.iter().enumerate() {
                tx.execute(
                    "UPDATE playlist_entries SET position = ?1 WHERE entry_id = ?2",
                    params![i as i64, e],
                )
                .map_err(db)?;
            }
            bump(tx, id)
        })
    }

    pub fn duplicate_playlist(&self, id: &PlaylistId) -> Result<PlaylistId> {
        let src = self.playlist(id)?;
        let copy = self.create_playlist(&format!("{} (copy)", src.summary.title))?;
        self.write(|tx| {
            tx.execute(
                "UPDATE playlists SET description = ?2 WHERE id = ?1",
                params![copy.to_string(), src.summary.description],
            )
            .map_err(db)?;
            for (i, (_, track, _)) in src.entries.iter().enumerate() {
                tx.execute(
                    "INSERT INTO playlist_entries (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                    params![copy.to_string(), track.to_string(), i as i64],
                )
                .map_err(db)?;
            }
            bump(tx, &copy)?;
            Ok(())
        })?;
        Ok(copy)
    }

    // ---- offline: pins and downloads ----------------------------------------------

    /// Keeps `track` offline for `reason`. Returns true when this created the first pin,
    /// i.e. the download should start.
    pub fn pin(&self, track: &Track, reason: &PinReason) -> Result<bool> {
        self.write(|tx| {
            put_track(tx, track)?;
            let before = pin_count(tx, &track.id)?;
            put_pin(tx, &track.id, reason)?;
            Ok(before == 0)
        })
        .inspect(|_| self.liked_details_changed(std::slice::from_ref(track)))
    }

    /// Drops one reason. Returns true when no pin is left, i.e. the download may go.
    pub fn unpin(&self, track: &TrackId, reason: &PinReason) -> Result<bool> {
        let (kind, r) = reason.parts();
        self.write(|tx| {
            tx.execute(
                "DELETE FROM pins WHERE track_id = ?1 AND kind = ?2 AND ref = ?3",
                params![track.to_string(), kind, r],
            )
            .map_err(db)?;
            Ok(pin_count(tx, track)? == 0)
        })
    }

    pub fn pins(&self, track: &TrackId) -> Result<Vec<PinReason>> {
        pins_of(&self.conn(), track)
    }

    /// Saves a playlist for offline: pins every entry now and every track added later.
    /// Returns the tracks that had no pin before (to download).
    pub fn save_playlist(&self, id: &PlaylistId) -> Result<Vec<TrackId>> {
        self.write(|tx| {
            live_playlist(tx, id)?;
            tx.execute(
                "UPDATE playlists SET saved = 1 WHERE id = ?1",
                [id.to_string()],
            )
            .map_err(db)?;
            let mut fresh = Vec::new();
            for t in playlist_track_ids(tx, id)? {
                if pin_count(tx, &t)? == 0 {
                    fresh.push(t.clone());
                }
                put_pin(tx, &t, &PinReason::Playlist(id.clone()))?;
            }
            fresh.dedup();
            Ok(fresh)
        })
    }

    /// Stops saving a playlist. Tracks pinned for other reasons stay; returns the
    /// tracks left with no pin (their downloads may be deleted).
    pub fn unsave_playlist(&self, id: &PlaylistId) -> Result<Vec<TrackId>> {
        self.write(|tx| {
            tx.execute(
                "UPDATE playlists SET saved = 0 WHERE id = ?1",
                [id.to_string()],
            )
            .map_err(db)?;
            let tracks = playlist_track_ids(tx, id)?;
            tx.execute(
                "DELETE FROM pins WHERE kind = 'playlist' AND ref = ?1",
                [id.to_string()],
            )
            .map_err(db)?;
            let mut orphans = Vec::new();
            for t in tracks {
                if pin_count(tx, &t)? == 0 && !orphans.contains(&t) {
                    orphans.push(t);
                }
            }
            Ok(orphans)
        })
    }

    pub fn update_download(&self, track: &TrackId, u: &DownloadUpdate) -> Result<()> {
        let now = now_ms();
        self.conn()
            .execute(
                "INSERT INTO downloads (track_id, state, path, bytes, format, failure, verified_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(track_id) DO UPDATE SET state = ?2, path = ?3, bytes = ?4, format = ?5,
                   failure = ?6, verified_at = ?7, updated_at = ?8",
                params![
                    track.to_string(),
                    u.state.as_str(),
                    u.path,
                    u.bytes as i64,
                    u.format,
                    u.failure,
                    u.verified.then_some(now),
                    now
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    /// Forgets a download (after its file was deleted).
    pub fn remove_download(&self, track: &TrackId) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "DELETE FROM downloads WHERE track_id = ?1",
                [track.to_string()],
            )
            .map_err(db)?;
            tx.execute(
                "DELETE FROM extras WHERE track_id = ?1",
                [track.to_string()],
            )
            .map_err(db)?;
            Ok(())
        })
    }

    pub fn download(&self, track: &TrackId) -> Result<Option<Download>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT state, path, bytes, format, failure, verified_at FROM downloads WHERE track_id = ?1",
                [track.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(db)?;
        let Some((state, path, bytes, format, failure, verified_at)) = row else {
            return Ok(None);
        };
        Ok(Some(Download {
            track: track.clone(),
            state: DownloadState::parse(&state)?,
            path,
            bytes: bytes.max(0) as u64,
            format,
            failure,
            verified_at,
            pins: pins_of(&conn, track)?,
        }))
    }

    /// The Offline Library tile: every ready, verified track, newest first.
    pub fn offline_library(&self) -> Result<Vec<TrackId>> {
        self.ids(
            "SELECT track_id FROM downloads WHERE state = 'ready' AND verified_at IS NOT NULL
             ORDER BY verified_at DESC, rowid DESC",
        )
    }

    /// Downloads that no pin keeps any more (safe to delete).
    pub fn unpinned_downloads(&self) -> Result<Vec<TrackId>> {
        self.ids(
            "SELECT d.track_id FROM downloads d
             WHERE NOT EXISTS (SELECT 1 FROM pins p WHERE p.track_id = d.track_id)
             ORDER BY d.updated_at",
        )
    }

    /// Pinned tracks with no ready download (to queue or retry).
    pub fn missing_downloads(&self) -> Result<Vec<TrackId>> {
        self.ids(
            "SELECT DISTINCT p.track_id FROM pins p
             LEFT JOIN downloads d ON d.track_id = p.track_id
             WHERE d.state IS NULL OR d.state != 'ready'
             ORDER BY p.created_at, p.track_id",
        )
    }

    /// Ready / total for a saved playlist's tile ("38 of 40 ready").
    pub fn playlist_readiness(&self, id: &PlaylistId) -> Result<(u32, u32)> {
        self.conn()
            .query_row(
                "SELECT COUNT(DISTINCT e.track_id),
                        COUNT(DISTINCT CASE WHEN d.state = 'ready' THEN e.track_id END)
                 FROM playlist_entries e LEFT JOIN downloads d ON d.track_id = e.track_id
                 WHERE e.playlist_id = ?1",
                [id.to_string()],
                |r| Ok((r.get::<_, u32>(1)?, r.get::<_, u32>(0)?)),
            )
            .map_err(db)
    }

    pub fn downloads_bytes(&self) -> Result<u64> {
        self.conn()
            .query_row("SELECT COALESCE(SUM(bytes), 0) FROM downloads", [], |r| {
                r.get::<_, i64>(0)
            })
            .map(|b| b.max(0) as u64)
            .map_err(db)
    }

    // ---- offline extras -----------------------------------------------------------

    pub fn set_extra(&self, track: &TrackId, kind: ExtraKind, state: &ExtraState) -> Result<()> {
        let (s, reason, bytes) = match state {
            ExtraState::Ready { bytes } => ("ready", None, *bytes as i64),
            ExtraState::Missing { reason } => ("missing", Some(reason.as_str()), 0),
            ExtraState::Off => ("off", None, 0),
        };
        self.conn()
            .execute(
                "INSERT INTO extras (track_id, kind, state, reason, bytes, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(track_id, kind) DO UPDATE SET state = ?3, reason = ?4, bytes = ?5, updated_at = ?6",
                params![track.to_string(), kind.as_str(), s, reason, bytes, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    /// Recorded extras for `track`; kinds never recorded are absent.
    pub fn extras(&self, track: &TrackId) -> Result<Vec<(ExtraKind, ExtraState)>> {
        let conn = self.conn();
        let mut st = conn
            .prepare(
                "SELECT kind, state, reason, bytes FROM extras WHERE track_id = ?1 ORDER BY kind",
            )
            .map_err(db)?;
        let rows = st
            .query_map([track.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        rows.into_iter()
            .map(|(k, s, reason, bytes)| {
                let state = match s.as_str() {
                    "ready" => ExtraState::Ready {
                        bytes: bytes.max(0) as u64,
                    },
                    "missing" => ExtraState::Missing {
                        reason: reason.unwrap_or_default(),
                    },
                    _ => ExtraState::Off,
                };
                Ok((ExtraKind::parse(&k)?, state))
            })
            .collect()
    }

    // ---- listening log ------------------------------------------------------------

    /// Records a listen. The caller decides private mode: nothing is written then.
    pub fn record_listen(&self, e: &ListenEvent) -> Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO history (track_id, played_at, played_ms, manual, device) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                e.track.to_string(),
                e.played_at,
                e.played_ms as i64,
                e.manual,
                e.device
            ],
        )
        .map_err(db)?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first; pass the last ID of the previous page to continue.
    pub fn history(&self, before: Option<i64>, limit: u32) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn();
        let mut st = conn
            .prepare(
                "SELECT id, track_id, played_at, played_ms, manual, device FROM history
                 WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(db)?;
        let rows = st
            .query_map(params![before.unwrap_or(i64::MAX), limit], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        rows.into_iter()
            .map(|(id, t, at, ms, manual, device)| {
                Ok(HistoryEntry {
                    id,
                    event: ListenEvent {
                        track: t.parse()?,
                        played_at: at,
                        played_ms: ms.max(0) as u64,
                        manual,
                        device,
                    },
                })
            })
            .collect()
    }

    pub fn play_count(&self, track: &TrackId) -> Result<u64> {
        self.conn()
            .query_row(
                "SELECT COUNT(*) FROM history WHERE track_id = ?1",
                [track.to_string()],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n.max(0) as u64)
            .map_err(db)
    }

    // ---- settings -----------------------------------------------------------------

    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)?;
        v.as_deref().map(parse).transpose()
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.conn()
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = ?2",
                params![key, json(value)?],
            )
            .map_err(db)?;
        Ok(())
    }

    // ---- background song info ----------------------------------------------------

    /// A stored lookup: `Some(value)` if found, `None` for a remembered miss, plus
    /// when it was fetched (Unix ms). Nothing stored returns `Ok(None)`.
    pub fn enrichment<T: DeserializeOwned>(
        &self,
        kind: &str,
        key: &str,
    ) -> Result<Option<(Option<T>, i64)>> {
        let row: Option<(bool, Option<String>, i64)> = self
            .conn()
            .query_row(
                "SELECT found, json, fetched_at FROM enrichment WHERE kind = ?1 AND key = ?2",
                params![kind, key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?;
        let Some((found, value, at)) = row else {
            return Ok(None);
        };
        let value = match (found, value.as_deref()) {
            (true, Some(v)) => Some(parse(v)?),
            _ => None,
        };
        Ok(Some((value, at)))
    }

    /// Stores a lookup's result; `None` remembers a miss.
    pub fn set_enrichment<T: Serialize>(
        &self,
        kind: &str,
        key: &str,
        value: Option<&T>,
    ) -> Result<()> {
        let v = value.map(json).transpose()?;
        self.conn()
            .execute(
                "INSERT INTO enrichment (kind, key, found, json, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(kind, key) DO UPDATE
                 SET found = ?3, json = ?4, fetched_at = ?5",
                params![kind, key, v.is_some(), v, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    fn ids(&self, sql: &str) -> Result<Vec<TrackId>> {
        let conn = self.conn();
        let mut st = conn.prepare(sql).map_err(db)?;
        let ids = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db)?;
        ids.into_iter().map(|s| s.parse()).collect()
    }
}

/// Blocked artists and tracks, for filtering automatic suggestions.
#[derive(Debug, Clone, Default)]
pub struct BlockFilter {
    artists: std::collections::HashSet<ArtistId>,
    tracks: std::collections::HashSet<TrackId>,
    /// The blocked songs, to recognise other uploads and versions of them.
    versions: versions::Versions,
    unwanted: Recordings,
    /// A song the listener likes isn't blocked for resembling another.
    liked: Arc<Recordings>,
}

impl BlockFilter {
    pub fn blocks(&self, t: &Track) -> bool {
        self.tracks.contains(&t.id)
            || (self.versions.contain(t) && !self.keeps(t))
            || t.artists
                .iter()
                .filter_map(|a| a.id.as_ref())
                .any(|a| self.artists.contains(a))
    }

    /// Whether the listener's likes speak for `t`: they liked this very entry, or another
    /// upload of the same recording while that recording isn't what is blocked.
    fn keeps(&self, t: &Track) -> bool {
        self.liked.has(&t.id) || (self.liked.contain(t) && !self.unwanted.contain(t))
    }

    /// For a song that is unwanted only for now. Without its details only this very entry
    /// is recognised.
    pub fn add_track(&mut self, id: TrackId, details: Option<&Track>) {
        self.tracks.insert(id);
        if let Some(t) = details {
            self.versions.add(t);
            self.unwanted.add(t);
        }
    }

    pub fn blocks_artist(&self, id: &ArtistId) -> bool {
        self.artists.contains(id)
    }
}

// ---- helpers ----------------------------------------------------------------------

fn user_version(conn: &Connection) -> Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(db)
}

/// Copies an older library to `<file>.v<N>.bak` before it is upgraded, so a
/// failed or faulty migration never costs the listener their library. One copy
/// per old version is kept; a new database needs none. An earlier copy is replaced
/// only once the new one is complete and checked.
fn backup_before_upgrade(conn: &Connection, path: &Path) -> Result<()> {
    let current = user_version(conn)?;
    if current == 0 || current >= schema::LATEST {
        return Ok(());
    }
    let named = |end: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".v{current}.{end}"));
        std::path::PathBuf::from(name)
    };
    let (backup, unfinished) = (named("bak"), named("bak.tmp"));
    if unfinished.exists() {
        std::fs::remove_file(&unfinished)?;
    }
    let written = conn
        .execute("VACUUM INTO ?1", params![unfinished.to_string_lossy()])
        .map_err(db)
        .and_then(|_| check_backup(&unfinished, current))
        .and_then(|()| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(&unfinished)?
                .sync_all()?;
            Ok(std::fs::rename(&unfinished, &backup)?)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&unfinished);
    }
    written?;
    tracing::info!(from = current, "library backed up before upgrading");
    Ok(())
}

/// Fails unless the copy at `path` is a whole library at `version`.
fn check_backup(path: &Path, version: u32) -> Result<()> {
    let copy = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(db)?;
    let state: String = copy
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(db)?;
    if state != "ok" || user_version(&copy)? != version {
        return Err(Error::internal(format!(
            "the library's backup is damaged: {state}"
        )));
    }
    Ok(())
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let current = user_version(conn)?;
    if current > schema::LATEST {
        return Err(Error::invalid(format!(
            "the library was written by a newer version of the app (schema {current}, this app knows {})",
            schema::LATEST
        )));
    }
    for (i, sql) in schema::MIGRATIONS.iter().enumerate().skip(current as usize) {
        let to = i as u32 + 1;
        let tx = conn.transaction().map_err(db)?;
        tx.execute_batch(sql).map_err(db)?;
        tx.pragma_update(None, "user_version", to).map_err(db)?;
        tx.commit().map_err(db)?;
        tracing::info!(to, "library migrated");
    }
    Ok(())
}

fn clean_title(t: &str) -> Result<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(Error::invalid("a playlist needs a name"));
    }
    Ok(t.chars().take(200).collect())
}

fn exists(conn: &Connection, sql: &str, arg: &str) -> Result<bool> {
    conn.query_row(sql, [arg], |_| Ok(()))
        .optional()
        .map(|o| o.is_some())
        .map_err(db)
}

fn put_track(tx: &Connection, t: &Track) -> Result<()> {
    tx.execute(
        "INSERT INTO tracks (id, json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET json = ?2, updated_at = ?3",
        params![t.id.to_string(), json(t)?, now_ms()],
    )
    .map_err(db)?;
    Ok(())
}

fn get_track(conn: &Connection, id: &TrackId) -> Result<Option<Track>> {
    let j: Option<String> = conn
        .query_row(
            "SELECT json FROM tracks WHERE id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    j.as_deref().map(parse).transpose()
}

fn live_playlist(conn: &Connection, id: &PlaylistId) -> Result<()> {
    if exists(
        conn,
        "SELECT 1 FROM playlists WHERE id = ?1 AND deleted_at IS NULL",
        &id.to_string(),
    )? {
        Ok(())
    } else {
        Err(Error::not_found("playlist"))
    }
}

fn is_saved(conn: &Connection, id: &PlaylistId) -> Result<bool> {
    conn.query_row(
        "SELECT saved FROM playlists WHERE id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )
    .map_err(db)
}

/// Removes one copy each, even when a track appears twice.
fn remove_entries(tx: &Connection, id: &PlaylistId, entries: &[PlaylistEntryId]) -> Result<()> {
    for e in entries {
        let track: Option<String> = tx
            .query_row(
                "DELETE FROM playlist_entries WHERE entry_id = ?1 AND playlist_id = ?2
                 RETURNING track_id",
                params![e.0, id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        let Some(track) = track else {
            return Err(Error::not_found("playlist entry"));
        };
        // Unpin only when no other copy of the track stays in the playlist.
        let still: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM playlist_entries WHERE playlist_id = ?1 AND track_id = ?2)",
                params![id.to_string(), track],
                |r| r.get(0),
            )
            .map_err(db)?;
        if !still {
            tx.execute(
                "DELETE FROM pins WHERE track_id = ?1 AND kind = 'playlist' AND ref = ?2",
                params![track, id.to_string()],
            )
            .map_err(db)?;
        }
    }
    Ok(())
}

/// Not a column of its own, so older versions of the app can still open the library.
fn layout_key(id: &PlaylistId) -> String {
    format!("playlist_groups:{id}")
}

fn put_layout<L: Serialize>(conn: &Connection, id: &PlaylistId, layout: Option<L>) -> Result<()> {
    match layout {
        Some(l) => conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![layout_key(id), json(&l)?],
        ),
        None => conn.execute("DELETE FROM settings WHERE key = ?1", [layout_key(id)]),
    }
    .map_err(db)?;
    Ok(())
}

fn check_revision(conn: &Connection, id: &PlaylistId, expected: u64) -> Result<()> {
    live_playlist(conn, id)?;
    let current: i64 = conn
        .query_row(
            "SELECT revision FROM playlists WHERE id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .map_err(db)?;
    if current as u64 != expected {
        return Err(Error::StaleRevision {
            current: current as u64,
        });
    }
    Ok(())
}

fn bump(conn: &Connection, id: &PlaylistId) -> Result<u64> {
    conn.query_row(
        "UPDATE playlists SET revision = revision + 1, updated_at = ?2 WHERE id = ?1 RETURNING revision",
        params![id.to_string(), now_ms()],
        |r| r.get::<_, i64>(0),
    )
    .map(|r| r as u64)
    .map_err(db)
}

fn entry_order(conn: &Connection, id: &PlaylistId) -> Result<Vec<i64>> {
    let mut st = conn
        .prepare("SELECT entry_id FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position")
        .map_err(db)?;
    st.query_map([id.to_string()], |r| r.get(0))
        .map_err(db)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db)
}

fn renumber(conn: &Connection, id: &PlaylistId) -> Result<()> {
    for (i, e) in entry_order(conn, id)?.iter().enumerate() {
        conn.execute(
            "UPDATE playlist_entries SET position = ?1 WHERE entry_id = ?2",
            params![i as i64, e],
        )
        .map_err(db)?;
    }
    Ok(())
}

fn playlist_track_ids(conn: &Connection, id: &PlaylistId) -> Result<Vec<TrackId>> {
    let mut st = conn
        .prepare(
            "SELECT track_id FROM playlist_entries WHERE playlist_id = ?1
             GROUP BY track_id ORDER BY MIN(position)",
        )
        .map_err(db)?;
    let ids = st
        .query_map([id.to_string()], |r| r.get::<_, String>(0))
        .map_err(db)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db)?;
    ids.into_iter().map(|s| s.parse()).collect()
}

fn pin_playlist_entries(conn: &Connection, id: &PlaylistId) -> Result<()> {
    for t in playlist_track_ids(conn, id)? {
        put_pin(conn, &t, &PinReason::Playlist(id.clone()))?;
    }
    Ok(())
}

fn put_pin(conn: &Connection, track: &TrackId, reason: &PinReason) -> Result<()> {
    let (kind, r) = reason.parts();
    conn.execute(
        "INSERT OR IGNORE INTO pins (track_id, kind, ref, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![track.to_string(), kind, r, now_ms()],
    )
    .map_err(db)?;
    Ok(())
}

fn pin_count(conn: &Connection, track: &TrackId) -> Result<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM pins WHERE track_id = ?1",
        [track.to_string()],
        |r| r.get(0),
    )
    .map_err(db)
}

fn pins_of(conn: &Connection, track: &TrackId) -> Result<Vec<PinReason>> {
    let mut st = conn
        .prepare("SELECT kind, ref FROM pins WHERE track_id = ?1 ORDER BY created_at, kind, ref")
        .map_err(db)?;
    let rows = st
        .query_map([track.to_string()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(db)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db)?;
    rows.iter()
        .map(|(k, r)| PinReason::from_parts(k, r))
        .collect()
}

fn summary(conn: &Connection, id: &PlaylistId) -> Result<PlaylistSummary> {
    let (title, description, revision, saved) = conn
        .query_row(
            "SELECT title, description, revision, saved FROM playlists WHERE id = ?1 AND deleted_at IS NULL",
            [id.to_string()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::not_found("playlist"))?;
    let track_count: u32 = conn
        .query_row(
            "SELECT COUNT(*) FROM playlist_entries WHERE playlist_id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .map_err(db)?;
    Ok(PlaylistSummary {
        id: id.clone(),
        title,
        description,
        revision: revision as u64,
        track_count,
        saved,
    })
}

#[cfg(test)]
mod upgrade_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// A library written by the first released schema, with one stored track.
    fn first_schema_library(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(schema::MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO tracks (id, json, updated_at) VALUES ('fake:a', ?1, 0)",
            params![
                serde_json::to_string(&Track {
                    id: "fake:a".parse().unwrap(),
                    title: "Old song".into(),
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
                })
                .unwrap()
            ],
        )
        .unwrap();
    }

    #[test]
    fn a_failed_backup_keeps_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        first_schema_library(&path);
        let backup = dir.path().join("library.db.v1.bak");
        std::fs::copy(&path, &backup).unwrap();
        // What a backup that was cut off left behind doesn't get in the way.
        std::fs::write(dir.path().join("library.db.v1.bak.tmp"), b"half").unwrap();
        let before = std::fs::read(&backup).unwrap();
        let files = || {
            let mut names: Vec<_> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch("BEGIN IMMEDIATE").unwrap(); // VACUUM fails in a transaction.
            assert!(backup_before_upgrade(&c, &path).is_err());
        }
        assert_eq!(std::fs::read(&backup).unwrap(), before);
        assert_eq!(files(), ["library.db", "library.db.v1.bak"]);

        // The real upgrade replaces it with a whole copy.
        std::fs::write(&backup, b"an old one").unwrap();
        Library::open(&path, "device").unwrap();
        check_backup(&backup, 1).unwrap();
        assert!(files().iter().all(|f| !f.ends_with(".tmp")));
        assert!(check_backup(&backup, 2).is_err());
    }

    #[test]
    fn an_old_library_is_backed_up_then_upgraded_with_its_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        first_schema_library(&path);

        let lib = Library::open(&path, "mac").unwrap();
        assert_eq!(lib.schema_version().unwrap(), schema::LATEST);
        let id: TrackId = "fake:a".parse().unwrap();
        assert_eq!(lib.track(&id).unwrap().unwrap().title, "Old song");

        let backup = dir.path().join("library.db.v1.bak");
        let old = Connection::open(&backup).unwrap();
        let v: u32 = old
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1, "the backup is the library as it was");
        let n: u32 = old
            .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn a_new_or_current_library_makes_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        drop(Library::open(&path, "mac").unwrap());
        drop(Library::open(&path, "mac").unwrap());
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .count();
        assert_eq!(backups, 0);
    }
}
