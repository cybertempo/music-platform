use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ids::DeviceId;

/// Everything a plugin may know about the machine it runs on. Plugins branch on
/// this instead of `cfg!(target_os)`, so they stay testable on any desktop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostEnv {
    pub os: Os,
    pub device_id: DeviceId,
    pub device_name: String,
    /// App-private persistent data: SQLite, settings, extractor binaries.
    pub data_dir: PathBuf,
    /// Disposable: artwork cache, `.part` files that may be discarded.
    pub cache_dir: PathBuf,
    /// User-visible download root, default `Music/<AppName>/`.
    pub music_root: PathBuf,
    /// Folders the local source scans. May include `music_root`.
    pub library_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Os {
    Android,
    MacOs,
    Linux,
    Windows,
}

impl Os {
    pub fn is_mobile(self) -> bool {
        matches!(self, Os::Android)
    }
    /// Hardlinks are only worth trying on desktop; Android shared storage
    /// (FUSE/sdcardfs) rejects them. Callers must still fall back to copy,
    /// because links also fail across volumes.
    pub fn may_hardlink(self) -> bool {
        !self.is_mobile()
    }
    /// Case-insensitive by default (APFS default, NTFS, Android shared storage),
    /// so the filename sanitizer must dedupe case-insensitively there.
    pub fn case_insensitive_fs(self) -> bool {
        !matches!(self, Os::Linux)
    }
}
