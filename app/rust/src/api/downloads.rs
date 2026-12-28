//! Songs saved for offline use (`downloads`, `downloadSettings` and `offlineExtras` in
//! the UI contract). The UI gets a short folder name, never a path.

use music_engine::{ExtraKind, ExtraState, downloads, runtime};

use super::commands::{on_engine, track_id};
use super::dto::BridgeError;
use super::engine::engine;
use crate::frb_generated::StreamSink;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedExtraKindDto {
    /// Title, artist, album, year.
    Info,
    Artwork,
    Lyrics,
    Credits,
}

impl SavedExtraKindDto {
    fn of(k: ExtraKind) -> Option<Self> {
        Some(match k {
            ExtraKind::Metadata => Self::Info,
            ExtraKind::Artwork => Self::Artwork,
            ExtraKind::Lyrics => Self::Lyrics,
            ExtraKind::Credits => Self::Credits,
            _ => return None,
        })
    }
}

impl From<SavedExtraKindDto> for ExtraKind {
    fn from(k: SavedExtraKindDto) -> Self {
        match k {
            SavedExtraKindDto::Info => Self::Metadata,
            SavedExtraKindDto::Artwork => Self::Artwork,
            SavedExtraKindDto::Lyrics => Self::Lyrics,
            SavedExtraKindDto::Credits => Self::Credits,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExtraChoiceDto {
    pub kind: SavedExtraKindDto,
    pub on: bool,
}

#[derive(Debug, Clone)]
pub struct SavedSongDto {
    pub track_id: String,
    /// `file://` address of the cover saved with it.
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DownloadsDto {
    /// Newest first.
    pub songs: Vec<SavedSongDto>,
    pub bytes: u64,
    /// e.g. `Music/Xendale`.
    pub folder: String,
    /// False when the last song had to be kept inside the app instead.
    pub folder_works: bool,
    /// Songs moved so far and in total, while they move to another folder.
    pub moving: Option<(u32, u32)>,
    pub extras: Vec<ExtraChoiceDto>,
}

#[derive(Debug, Clone)]
pub struct SavedExtraDto {
    pub kind: SavedExtraKindDto,
    /// The listener doesn't want it with this song.
    pub off: bool,
    /// Why it isn't there: `waiting`, `not_found`, `try_later`, `turned_off`,
    /// `needs_wifi`.
    pub missing: Option<String>,
    pub bytes: u64,
}

/// Saves a track for offline play. Answers when the audio is saved; the extras follow.
pub async fn save_track(id: String) -> Result<(), BridgeError> {
    let id = track_id(&id)?;
    on_engine(move |e| async move { e.save(&id).await.map(|_| ()) }).await
}

/// Removes a saved track and deletes its file, unless a saved playlist needs it.
pub async fn unsave_track(id: String) -> Result<(), BridgeError> {
    let id = track_id(&id)?;
    on_engine(move |e| async move { e.unsave(&id).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn downloads() -> Result<DownloadsDto, BridgeError> {
    let e = engine()?;
    let s = e.downloads_status();
    let count = |n| u32::try_from(n).unwrap_or(u32::MAX);
    Ok(DownloadsDto {
        songs: e
            .saved_tracks()
            .iter()
            .map(|id| SavedSongDto {
                track_id: id.to_string(),
                cover_url: e.saved_cover(id).map(|p| format!("file://{}", p.display())),
            })
            .collect(),
        bytes: s.bytes,
        folder: s.folder,
        folder_works: s.folder_works,
        moving: s.moving.map(|m| (count(m.done), count(m.total))),
        extras: s
            .extras
            .into_iter()
            .filter_map(|(k, on)| SavedExtraKindDto::of(k).map(|kind| ExtraChoiceDto { kind, on }))
            .collect(),
    })
}

/// Fires after every change to the downloads. If the engine isn't started the stream
/// just closes.
pub fn downloads_events(sink: StreamSink<()>) {
    let Ok(e) = engine() else { return };
    let mut rx = e.downloads_changed();
    runtime::spawn(async move {
        while rx.changed().await.is_ok() {
            if sink.add(()).is_err() {
                break;
            }
            // Many songs changing at once are one update to the screen.
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    });
}

/// What was saved with a song, or why not.
#[flutter_rust_bridge::frb(sync)]
pub fn saved_extras(id: String) -> Result<Vec<SavedExtraDto>, BridgeError> {
    let all = engine()?.saved_extras(&track_id(&id)?);
    Ok(all
        .into_iter()
        .filter_map(|(k, state)| {
            let (off, missing, bytes) = match state {
                ExtraState::Ready { bytes } => (false, None, bytes),
                ExtraState::Missing { reason } => (false, Some(reason), 0),
                ExtraState::Off => (true, None, 0),
            };
            Some(SavedExtraDto {
                kind: SavedExtraKindDto::of(k)?,
                off,
                missing,
                bytes,
            })
        })
        .collect())
}

/// Chooses what is saved with songs from now on, and with the ones already saved when
/// `apply_to_existing` is set.
pub async fn set_download_extra(
    kind: SavedExtraKindDto,
    on: bool,
    apply_to_existing: bool,
) -> Result<(), BridgeError> {
    on_engine(move |e| async move {
        e.set_download_extra(kind.into(), on, apply_to_existing)
            .await
    })
    .await
}

/// Saves songs under the folder the shell's picker returned (`None`: the usual one) and
/// moves the saved ones there.
pub async fn set_download_folder(path: Option<String>) -> Result<(), BridgeError> {
    on_engine(move |e| async move {
        e.set_download_folder(path.map(Into::into)).await?;
        super::local::downloads_moved(e.download_folder());
        Ok(())
    })
    .await
}

const _: () = assert!(downloads::EXTRAS.len() == 4, "map a new extra above");
