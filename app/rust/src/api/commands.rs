//! Commands from the UI: search, play, transport, queue edits, likes and blocks.
//!
//! Queue edits take the queue revision the UI last saw. If the queue changed since,
//! the edit is refused with `stale_revision` and the UI refreshes and retries, as
//! the UI contract describes.

use music_core::{
    Continuation, QueueEntryId, SearchItem, SearchKind, SearchQuery, SourceId, TrackId,
};
use music_engine::{EndBehaviour, Engine, RepeatMode, ShuffleMode, runtime};
use music_library::{BlockId, BlockTarget};

use super::dto::{BridgeError, TrackBlockDto, TrackDto};
use super::engine::engine;

pub(crate) fn invalid(message: impl Into<String>) -> BridgeError {
    BridgeError {
        kind: "invalid".into(),
        message: message.into(),
        retryable: false,
    }
}

pub(crate) fn track_id(id: &str) -> Result<TrackId, BridgeError> {
    id.parse()
        .map_err(|_| invalid(format!("not a track id: {id}")))
}

pub(crate) fn track_ids(ids: &[String]) -> Result<Vec<TrackId>, BridgeError> {
    ids.iter().map(|i| track_id(i)).collect()
}

/// Runs `f` on the engine's runtime (FRB's async executor is not tokio).
pub(crate) async fn on_engine<T, F, Fut>(f: F) -> Result<T, BridgeError>
where
    T: Send + 'static,
    F: FnOnce(Engine) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = music_core::Result<T>> + Send + 'static,
{
    let e = engine()?.clone();
    runtime::spawn(async move { f(e).await })
        .await
        .map_err(|e| BridgeError {
            kind: "internal".into(),
            message: e.to_string(),
            retryable: false,
        })?
        .map_err(Into::into)
}

// ---- search -------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum SearchKindDto {
    Tracks,
    Albums,
    Artists,
    Playlists,
}

#[derive(Debug, Clone)]
pub enum SearchItemDto {
    Track(TrackDto),
    Album {
        id: String,
        title: String,
        artist: String,
        year: Option<u16>,
        artwork_url: Option<String>,
    },
    Artist {
        id: String,
        name: String,
        artwork_url: Option<String>,
    },
    Playlist {
        id: String,
        title: String,
        owner: Option<String>,
        artwork_url: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct SourceResultsDto {
    pub source: String,
    pub items: Vec<SearchItemDto>,
    /// Pass back with the same query and source for the next page.
    pub continuation: Option<String>,
    /// Set when this source failed; the others' results are still good.
    pub error: Option<BridgeError>,
}

/// Searches every source that can. `source` + `continuation` fetch the next page
/// from one source.
pub async fn search(
    text: String,
    kind: SearchKindDto,
    source: Option<String>,
    continuation: Option<String>,
) -> Result<Vec<SourceResultsDto>, BridgeError> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Ok(vec![]);
    }
    let only = source
        .map(|s| SourceId::new(s).map_err(|e| invalid(e.to_string())))
        .transpose()?;
    let query = SearchQuery {
        text,
        kind: match kind {
            SearchKindDto::Tracks => SearchKind::Tracks,
            SearchKindDto::Albums => SearchKind::Albums,
            SearchKindDto::Artists => SearchKind::Artists,
            SearchKindDto::Playlists => SearchKind::Playlists,
        },
        continuation: continuation.map(Continuation),
    };
    let results =
        on_engine(move |e| async move { Ok(e.search(&query, only.as_ref()).await) }).await?;
    Ok(results
        .into_iter()
        .map(|r| match r.result {
            Ok(page) => SourceResultsDto {
                source: r.source.to_string(),
                items: page.items.iter().map(item_dto).collect(),
                continuation: page.next.map(|c| c.0),
                error: None,
            },
            Err(e) => SourceResultsDto {
                source: r.source.to_string(),
                items: vec![],
                continuation: None,
                error: Some(e.into()),
            },
        })
        .collect())
}

pub(crate) use music_core::artwork::cover_url as art;

pub(crate) fn item_dto(i: &SearchItem) -> SearchItemDto {
    match i {
        SearchItem::Track(t) => SearchItemDto::Track(t.into()),
        SearchItem::Album(a) => SearchItemDto::Album {
            id: a.id.to_string(),
            title: a.title.clone(),
            artist: a
                .artists
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            year: a.year,
            artwork_url: art(&a.artwork),
        },
        SearchItem::Artist(a) => SearchItemDto::Artist {
            id: a.id.to_string(),
            name: a.name.clone(),
            artwork_url: art(&a.artwork),
        },
        SearchItem::Playlist(p) => SearchItemDto::Playlist {
            id: p.id.to_string(),
            title: p.title.clone(),
            owner: p.owner.clone(),
            artwork_url: art(&p.artwork),
        },
    }
}

/// A track's details, from the library or its source.
pub async fn track(id: String) -> Result<TrackDto, BridgeError> {
    let id = track_id(&id)?;
    on_engine(move |e| async move { e.track(&id).await.map(|t| (&t).into()) }).await
}

// ---- playback -----------------------------------------------------------------

/// Replaces the queue with `track_ids` and plays the one at `start`.
pub async fn play_tracks(track_ids: Vec<String>, start: u32) -> Result<(), BridgeError> {
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move { e.play_tracks(&ids, start as usize).await }).await
}

/// Plays an entry already in the queue.
pub async fn play_entry(entry_id: u64) -> Result<(), BridgeError> {
    on_engine(move |e| async move { e.play_entry(QueueEntryId(entry_id), 0).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn pause() -> Result<(), BridgeError> {
    engine()?.pause();
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn resume() -> Result<(), BridgeError> {
    engine()?.resume();
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn seek(position_ms: u64) -> Result<(), BridgeError> {
    engine()?.seek(position_ms);
    Ok(())
}

pub async fn next() -> Result<(), BridgeError> {
    on_engine(|e| async move { e.next().await }).await
}

pub async fn previous() -> Result<(), BridgeError> {
    on_engine(|e| async move { e.previous().await }).await
}

/// Saves a track for offline play (audio only; extras come with the downloads work).
pub async fn save_track(id: String) -> Result<(), BridgeError> {
    let id = track_id(&id)?;
    on_engine(move |e| async move { e.save(&id).await.map(|_| ()) }).await
}

/// Every song saved on this device, newest first, so the offline list survives
/// a restart.
#[flutter_rust_bridge::frb(sync)]
pub fn saved_track_ids() -> Result<Vec<String>, BridgeError> {
    Ok(engine()?
        .saved_tracks()
        .into_iter()
        .map(|t| t.to_string())
        .collect())
}

/// Why the library couldn't be opened, if it couldn't (shown at start).
#[flutter_rust_bridge::frb(sync)]
pub fn library_problem() -> Result<Option<String>, BridgeError> {
    Ok(engine()?.library_problem())
}

/// Empties the streamed-song cache, except what is playing or preloaded now.
/// Saved songs are kept.
pub async fn clear_cache() -> Result<(), BridgeError> {
    on_engine(|e| async move { e.clear_cache().await }).await
}

// ---- queue --------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum RepeatDto {
    Off,
    One,
    All,
    Count(u32),
}

#[derive(Debug, Clone)]
pub enum EndBehaviourDto {
    Stop,
    Radio,
    Fallback(String),
}

/// "Play next": after the current entry. Returns the new entry's ID.
pub async fn queue_play_next(track_id: String, expected_revision: u64) -> Result<u64, BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move {
        let t = e.track(&id).await?;
        e.edit_queue(|q| q.play_next(Some(expected_revision), t))
            .map(|x| x.0)
    })
    .await
}

/// "Add to queue": after other manual entries, ahead of radio. Returns new entry IDs.
pub async fn queue_add(
    track_ids: Vec<String>,
    expected_revision: u64,
) -> Result<Vec<u64>, BridgeError> {
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move {
        let mut tracks = Vec::with_capacity(ids.len());
        for id in &ids {
            tracks.push(e.track(id).await?);
        }
        e.edit_queue(|q| q.add_to_queue(Some(expected_revision), tracks))
            .map(|v| v.into_iter().map(|x| x.0).collect())
    })
    .await
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_remove(entry_id: u64, expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.remove(Some(expected_revision), QueueEntryId(entry_id)))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_move(entry_id: u64, to: u32, expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| {
        q.move_entry(Some(expected_revision), QueueEntryId(entry_id), to as usize)
    })?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_pin(entry_id: u64, pinned: bool, expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.pin(Some(expected_revision), QueueEntryId(entry_id), pinned))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_clear(expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.clear(Some(expected_revision)))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_set_repeat(mode: RepeatDto, expected_revision: u64) -> Result<(), BridgeError> {
    let mode = match mode {
        RepeatDto::Off => RepeatMode::Off,
        RepeatDto::One => RepeatMode::One,
        RepeatDto::All => RepeatMode::All,
        RepeatDto::Count(n) => RepeatMode::Count(n),
    };
    Ok(engine()?.edit_queue(|q| q.set_repeat(Some(expected_revision), mode))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_set_shuffle(on: bool, expected_revision: u64) -> Result<(), BridgeError> {
    let mode = if on {
        ShuffleMode::Tracks
    } else {
        ShuffleMode::Off
    };
    Ok(engine()?.edit_queue(|q| q.set_shuffle(Some(expected_revision), mode, seed()))?)
}

pub(super) fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_set_end_behaviour(
    end: EndBehaviourDto,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let end = match end {
        EndBehaviourDto::Stop => EndBehaviour::Stop,
        EndBehaviourDto::Radio => EndBehaviour::Radio,
        EndBehaviourDto::Fallback(p) => EndBehaviour::Fallback(
            p.parse()
                .map_err(|_| invalid(format!("not a playlist id: {p}")))?,
        ),
    };
    Ok(engine()?.edit_queue(|q| q.set_end_behaviour(Some(expected_revision), end))?)
}

// ---- likes and blocks ---------------------------------------------------------

pub async fn like(track_id: String) -> Result<(), BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move { e.like(&id).await }).await
}

/// Takes back the like, also one given to another upload of the same recording.
pub async fn unlike(track_id: String) -> Result<(), BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move { e.unlike(&id).await }).await
}

/// Those of `track_ids` to show as liked. YouTube Music has many songs more than once, and
/// a like counts for every upload of the recording.
pub async fn liked_among(track_ids: Vec<String>) -> Result<Vec<String>, BridgeError> {
    let ids = (track_ids.iter())
        .map(|t| self::track_id(t))
        .collect::<Result<Vec<_>, _>>()?;
    let liked = on_engine(move |e| async move { e.liked_among(&ids).await }).await?;
    Ok(liked.into_iter().map(|t| t.to_string()).collect())
}

/// The liked songs, newest first, each recording once.
#[flutter_rust_bridge::frb(sync)]
pub fn liked_track_ids() -> Result<Vec<String>, BridgeError> {
    Ok(engine()?
        .library()
        .liked()?
        .into_iter()
        .map(|t| t.to_string())
        .collect())
}

/// Stops radio and suggestions from offering this track again. Returns the block ID.
#[flutter_rust_bridge::frb(sync)]
pub fn block_track(track_id: String) -> Result<i64, BridgeError> {
    let id = self::track_id(&track_id)?;
    Ok(engine()?.block_track(&id)?.0)
}

/// The blocked songs, oldest first, so the library can list them after a restart.
/// Artist blocks are left out; nothing creates them yet.
#[flutter_rust_bridge::frb(sync)]
pub fn track_blocks() -> Result<Vec<TrackBlockDto>, BridgeError> {
    Ok(engine()?
        .library()
        .blocks()?
        .into_iter()
        .filter_map(|b| match b.target {
            BlockTarget::Track(t) => Some(TrackBlockDto {
                block_id: b.id.0,
                track_id: t.to_string(),
                created_at: b.created_at,
            }),
            BlockTarget::Artist(_) => None,
        })
        .collect())
}

#[flutter_rust_bridge::frb(sync)]
pub fn unblock(block_id: i64) -> Result<(), BridgeError> {
    Ok(engine()?.library().unblock(BlockId(block_id))?)
}

// ---- UI preferences -----------------------------------------------------------

/// Settings key holding the UI's own preferences (skin, colour profile, layout).
/// The engine stores them but never reads them.
const UI_PREFS_KEY: &str = "ui_prefs";

/// The UI's preferences as one JSON object (`{}` when none are saved).
#[flutter_rust_bridge::frb(sync)]
pub fn ui_prefs_json() -> Result<String, BridgeError> {
    let v: Option<serde_json::Value> = engine()?.library().setting(UI_PREFS_KEY)?;
    Ok(v.unwrap_or_else(|| serde_json::json!({})).to_string())
}

/// Sets (`value_json` = any JSON value) or removes (`None`) one preference.
#[flutter_rust_bridge::frb(sync)]
pub fn set_ui_pref(key: String, value_json: Option<String>) -> Result<(), BridgeError> {
    let lib = engine()?.library();
    let mut prefs: serde_json::Map<String, serde_json::Value> =
        lib.setting(UI_PREFS_KEY)?.unwrap_or_default();
    match value_json {
        Some(v) => {
            let v = serde_json::from_str(&v).map_err(|e| invalid(format!("not JSON: {e}")))?;
            prefs.insert(key, v);
        }
        None => {
            prefs.remove(&key);
        }
    }
    Ok(lib.set_setting(UI_PREFS_KEY, &prefs)?)
}
