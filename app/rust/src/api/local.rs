//! The listener's music folders (`localFolders` in the UI contract). The shell opens
//! the folder picker and passes the chosen path here; the UI never sees a path, only
//! folder IDs and display labels.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use music_core::HostEnv;
use music_engine::runtime;
use source_local::LocalSource;

use super::dto::BridgeError;
use crate::folders::{AddError, FolderView, Folders};
use crate::frb_generated::StreamSink;

static FOLDERS: OnceLock<Arc<Folders>> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct LocalFolderDto {
    pub folder_id: String,
    pub display_label: String,
    pub track_count: u32,
    /// Unix milliseconds of the last finished scan.
    pub last_scan_ms: Option<i64>,
    pub scanning: bool,
    /// 0.0 to 1.0 while scanning.
    pub progress: f64,
    /// Stable codes: `folder_not_found`, `unreadable_files:<count>`.
    pub errors: Vec<String>,
}

impl From<FolderView> for LocalFolderDto {
    fn from(v: FolderView) -> Self {
        Self {
            folder_id: v.folder_id,
            display_label: v.display_label,
            track_count: v.track_count,
            last_scan_ms: v.last_scan_ms,
            scanning: v.scanning,
            progress: v.progress,
            errors: v.errors,
        }
    }
}

/// What [`start`] needs from the engine's config, taken before the engine owns it.
#[flutter_rust_bridge::frb(ignore)]
pub struct Dirs {
    data_dir: PathBuf,
    library_dirs: Vec<PathBuf>,
    downloads: PathBuf,
}

impl Dirs {
    #[flutter_rust_bridge::frb(ignore)]
    pub fn of(env: &HostEnv, downloads: PathBuf) -> Self {
        Self {
            data_dir: env.data_dir.clone(),
            library_dirs: env.library_dirs.clone(),
            downloads,
        }
    }
}

/// Called once from `start_engine`: loads the saved folders and runs the first scan
/// in the background (search simply finds more as it completes).
#[flutter_rust_bridge::frb(ignore)]
pub fn start(dirs: &Dirs, source: Arc<LocalSource>) {
    let folders = Arc::new(Folders::load(
        &dirs.data_dir,
        &dirs.library_dirs,
        dirs.downloads.clone(),
        source,
    ));
    if FOLDERS.set(folders.clone()).is_ok() {
        runtime::spawn(async move { folders.rescan().await });
    }
}

/// The songs the app saved moved to `folder`: leave that one out of the scans.
#[flutter_rust_bridge::frb(ignore)]
pub(crate) fn downloads_moved(folder: PathBuf) {
    let Some(f) = FOLDERS.get().cloned() else {
        return;
    };
    if f.set_downloads(folder) {
        runtime::spawn(async move { f.rescan().await });
    }
}

fn folders() -> Result<&'static Arc<Folders>, BridgeError> {
    super::engine::engine()?;
    // Started without a local source: the feature is off in this build.
    FOLDERS
        .get()
        .ok_or_else(|| music_core::Error::unsupported("music folders").into())
}

fn rejected(kind: &str, message: &str) -> BridgeError {
    BridgeError {
        kind: kind.into(),
        message: message.into(),
        retryable: false,
    }
}

#[flutter_rust_bridge::frb(sync)]
pub fn local_folders() -> Vec<LocalFolderDto> {
    folders().map_or_else(
        |_| Vec::new(),
        |f| f.snapshot().into_iter().map(Into::into).collect(),
    )
}

/// Every song found in the music folders, sorted by title (the Local files list).
/// Empty before the engine starts.
#[flutter_rust_bridge::frb(sync)]
pub fn local_tracks() -> Vec<super::dto::TrackDto> {
    folders().map_or_else(
        |_| Vec::new(),
        |f| f.tracks().iter().map(Into::into).collect(),
    )
}

/// The folder list now and after every change, including scan progress about four
/// times a second while scanning. If the engine isn't started the stream just closes.
pub fn local_folders_events(sink: StreamSink<Vec<LocalFolderDto>>) {
    let Ok(f) = folders() else { return };
    let f = f.clone();
    let mut rx = f.subscribe();
    runtime::spawn(async move {
        loop {
            let snap: Vec<LocalFolderDto> = f.snapshot().into_iter().map(Into::into).collect();
            if sink.add(snap).is_err() {
                break;
            }
            if rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Adds a folder the shell's picker returned, then scans. Returns its ID.
pub async fn add_local_folder(path: String) -> Result<String, BridgeError> {
    let f = folders()?.clone();
    let id = f.add(PathBuf::from(path)).map_err(|e| match e {
        AddError::NotAFolder => rejected("not_found", "That folder can't be opened."),
        AddError::AlreadyAdded => rejected("invalid", "That folder is already added."),
        AddError::DownloadsFolder => rejected(
            "invalid",
            "That's where the app keeps its downloads; they're already in your library.",
        ),
    })?;
    runtime::spawn(async move { f.rescan().await });
    Ok(id)
}

/// Removes a folder; its songs leave search after the rescan that follows.
pub async fn remove_local_folder(folder_id: String) -> Result<(), BridgeError> {
    let f = folders()?.clone();
    if !f.remove(&folder_id) {
        return Err(rejected("not_found", "No such folder."));
    }
    runtime::spawn(async move { f.rescan().await });
    Ok(())
}

/// Rescans. One scan covers every folder, so any folder ID starts the same scan.
pub async fn rescan_local_folder(folder_id: String) -> Result<(), BridgeError> {
    let f = folders()?.clone();
    if !f.contains(&folder_id) {
        return Err(rejected("not_found", "No such folder."));
    }
    runtime::spawn(async move { f.rescan().await });
    Ok(())
}
