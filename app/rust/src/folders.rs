//! The listener's music folders: which ones, saved across restarts, and their scan
//! state for the `localFolders` read. Paths stay here and in the shell; the UI only
//! ever sees a folder ID and a display label.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use source_local::LocalSource;
use tokio::sync::watch;

/// One folder as the UI sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderView {
    pub folder_id: String,
    pub display_label: String,
    pub track_count: u32,
    pub last_scan_ms: Option<i64>,
    pub scanning: bool,
    /// 0.0 to 1.0 while scanning.
    pub progress: f64,
    /// Stable codes: `folder_not_found`, `unreadable_files:<count>`.
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Saved {
    path: PathBuf,
    last_scan_ms: Option<i64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    folders: Vec<Saved>,
}

/// Why a folder can't be added.
#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    NotAFolder,
    AlreadyAdded,
    /// The app's own downloads folder: its songs are already listed as saved.
    DownloadsFolder,
}

pub struct Folders {
    file: PathBuf,
    downloads: Mutex<PathBuf>,
    source: Arc<LocalSource>,
    saved: Mutex<Vec<Saved>>,
    /// Bumped on every change; the `localFolders` stream wakes on it.
    changed: watch::Sender<u64>,
}

impl Folders {
    /// Loads the saved list from `data_dir`, or starts from `initial` (the shell's
    /// default folders) the first time. The downloads folder is never a root.
    pub fn load(
        data_dir: &Path,
        initial: &[PathBuf],
        downloads: PathBuf,
        source: Arc<LocalSource>,
    ) -> Self {
        let file = data_dir.join("local-folders.json");
        let saved = match std::fs::read(&file) {
            Ok(raw) => serde_json::from_slice::<File>(&raw)
                .map(|f| f.folders)
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "local-folders.json unreadable; starting over");
                    Vec::new()
                }),
            Err(_) => initial
                .iter()
                .filter(|p| **p != downloads)
                .map(|p| Saved {
                    path: p.clone(),
                    last_scan_ms: None,
                })
                .collect(),
        };
        source.set_excluded(vec![downloads.clone()]);
        source.set_roots(saved.iter().map(|s| s.path.clone()).collect());
        let (changed, _) = watch::channel(0);
        Self {
            file,
            downloads: Mutex::new(downloads),
            source,
            saved: Mutex::new(saved),
            changed,
        }
    }

    /// Follows the downloads folder when the listener changes it, and stops listing it
    /// as one of their own folders. Returns whether a rescan is needed.
    pub fn set_downloads(&self, path: PathBuf) -> bool {
        let mut downloads = self.downloads.lock().unwrap_or_else(|e| e.into_inner());
        if *downloads == path {
            return false;
        }
        self.source.set_excluded(vec![path.clone()]);
        *downloads = path.clone();
        drop(downloads);
        self.remove(&folder_id(&path));
        true
    }

    /// Every song found in the folders, sorted by title.
    pub fn tracks(&self) -> Vec<music_core::Track> {
        self.source.tracks()
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn bump(&self) {
        self.changed.send_modify(|n| *n = n.wrapping_add(1));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Saved>> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn persist(&self, saved: &[Saved]) {
        let body = File {
            folders: saved.to_vec(),
        };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = self.file.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&body)?)?;
            std::fs::rename(&tmp, &self.file)
        };
        if let Err(e) = write() {
            tracing::error!(error = %e, "could not save the music folder list");
        }
    }

    /// Adds a folder the listener picked and returns its ID. Scanning is separate.
    pub fn add(&self, path: PathBuf) -> Result<String, AddError> {
        if !path.is_dir() {
            return Err(AddError::NotAFolder);
        }
        if path == *self.downloads.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(AddError::DownloadsFolder);
        }
        let mut saved = self.lock();
        if saved.iter().any(|s| s.path == path) {
            return Err(AddError::AlreadyAdded);
        }
        saved.push(Saved {
            path: path.clone(),
            last_scan_ms: None,
        });
        self.persist(&saved);
        self.source
            .set_roots(saved.iter().map(|s| s.path.clone()).collect());
        drop(saved);
        self.bump();
        Ok(folder_id(&path))
    }

    /// Removes a folder by ID. Its songs leave search at the next scan.
    pub fn remove(&self, id: &str) -> bool {
        let mut saved = self.lock();
        let before = saved.len();
        saved.retain(|s| folder_id(&s.path) != id);
        if saved.len() == before {
            return false;
        }
        self.persist(&saved);
        self.source
            .set_roots(saved.iter().map(|s| s.path.clone()).collect());
        drop(saved);
        self.bump();
        true
    }

    pub fn contains(&self, id: &str) -> bool {
        self.lock().iter().any(|s| folder_id(&s.path) == id)
    }

    /// Scans every folder (one scan covers them all), publishing progress while it
    /// runs, then records the time.
    pub async fn rescan(&self) {
        self.bump();
        let scan = self.source.rescan();
        tokio::pin!(scan);
        let result = loop {
            tokio::select! {
                r = &mut scan => break r,
                () = tokio::time::sleep(Duration::from_millis(250)) => self.bump(),
            }
        };
        match result {
            Ok(r) => {
                tracing::info!(
                    tracks = r.tracks,
                    unreadable = r.unreadable,
                    missing_roots = r.missing_roots,
                    "local music scanned"
                );
                let now = now_ms();
                let mut saved = self.lock();
                let scanned = self.source.roots();
                for s in saved.iter_mut().filter(|s| scanned.contains(&s.path)) {
                    s.last_scan_ms = Some(now);
                }
                self.persist(&saved);
            }
            Err(e) => tracing::warn!(error = %e, "local music scan failed"),
        }
        self.bump();
    }

    pub fn snapshot(&self) -> Vec<FolderView> {
        let saved = self.lock().clone();
        let stats = self.source.folder_stats();
        let progress = self.source.scan_progress();
        saved
            .iter()
            .map(|s| {
                let st = stats.get(&s.path);
                let mut errors = Vec::new();
                if st.is_some_and(|st| st.missing) {
                    errors.push("folder_not_found".to_owned());
                }
                if let Some(n) = st.map(|st| st.unreadable).filter(|n| *n > 0) {
                    errors.push(format!("unreadable_files:{n}"));
                }
                FolderView {
                    folder_id: folder_id(&s.path),
                    display_label: label(&s.path),
                    track_count: st.map_or(0, |st| st.tracks as u32),
                    last_scan_ms: s.last_scan_ms,
                    scanning: progress.is_some(),
                    progress: progress.map_or(0.0, |p| {
                        if p.total == 0 {
                            0.0
                        } else {
                            p.done as f64 / p.total as f64
                        }
                    }),
                    errors,
                }
            })
            .collect()
    }
}

/// Stable, opaque and path-free: the first 16 hex digits of the path's SHA-256.
pub fn folder_id(path: &Path) -> String {
    let digest = Sha256::digest(path.to_string_lossy().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The folder's own name, e.g. `Music`; the whole path never reaches the UI.
fn label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("Music");
        let downloads = music.join("Xendale");
        std::fs::create_dir_all(&downloads).unwrap();
        (dir, music, downloads)
    }

    fn source(dir: &Path) -> Arc<LocalSource> {
        Arc::new(LocalSource::new(vec![], dir.join("art")).unwrap())
    }

    #[tokio::test]
    async fn first_start_uses_the_defaults_and_later_starts_the_saved_list() {
        let (dir, music, downloads) = setup();
        let data = dir.path().join("data");
        let f = Folders::load(
            &data,
            &[music.clone(), downloads.clone()],
            downloads.clone(),
            source(dir.path()),
        );
        let snap = f.snapshot();
        assert_eq!(snap.len(), 1, "the downloads folder is not a root");
        assert_eq!(snap[0].display_label, "Music");
        assert_eq!(snap[0].folder_id, folder_id(&music));
        assert_eq!(snap[0].folder_id.len(), 16);
        assert!(!snap[0].folder_id.contains('/'));

        f.rescan().await;
        assert!(f.snapshot()[0].last_scan_ms.is_some());
        assert!(f.remove(&folder_id(&music)));
        assert!(!f.remove(&folder_id(&music)));

        // A later start keeps the listener's list (now empty), not the defaults.
        let again = Folders::load(
            &data,
            std::slice::from_ref(&music),
            downloads,
            source(dir.path()),
        );
        assert!(again.snapshot().is_empty());
    }

    #[tokio::test]
    async fn add_validates_and_rescan_reports_per_folder() {
        let (dir, music, downloads) = setup();
        let src = source(dir.path());
        let f = Folders::load(
            &dir.path().join("data"),
            &[],
            downloads.clone(),
            src.clone(),
        );
        assert_eq!(f.add(dir.path().join("nope")), Err(AddError::NotAFolder));
        assert_eq!(f.add(downloads.clone()), Err(AddError::DownloadsFolder));
        let id = f.add(music.clone()).unwrap();
        assert_eq!(f.add(music.clone()), Err(AddError::AlreadyAdded));
        assert!(f.contains(&id));
        assert_eq!(src.roots(), vec![music.clone()]);

        std::fs::write(music.join("broken.mp3"), b"not audio").unwrap();
        let rx = f.subscribe();
        f.rescan().await;
        assert!(rx.has_changed().unwrap(), "the stream is woken");
        let v = &f.snapshot()[0];
        assert!(!v.scanning);
        assert_eq!(v.track_count, 0);
        assert_eq!(v.errors, vec!["unreadable_files:1".to_owned()]);

        std::fs::remove_dir_all(&music).unwrap();
        f.rescan().await;
        assert_eq!(f.snapshot()[0].errors, vec!["folder_not_found".to_owned()]);
    }

    #[tokio::test]
    async fn the_downloads_folder_can_move() {
        let (dir, music, downloads) = setup();
        let picked = dir.path().join("Picked");
        std::fs::create_dir_all(&picked).unwrap();
        let f = Folders::load(
            &dir.path().join("data"),
            std::slice::from_ref(&music),
            downloads.clone(),
            source(dir.path()),
        );
        f.add(picked.clone()).unwrap();
        assert!(!f.set_downloads(downloads.clone()), "same folder");
        assert!(f.set_downloads(picked.clone()));
        assert_eq!(f.snapshot().len(), 1, "no longer a music folder");
        assert_eq!(f.add(picked), Err(AddError::DownloadsFolder));
        assert!(f.add(downloads).is_ok());
    }
}
