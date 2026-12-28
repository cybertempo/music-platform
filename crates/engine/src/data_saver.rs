//! Data saver: uses less mobile data, only when the listener asks for it.
//!
//! While it is active, streams use a smaller version, songs already in the cache play
//! from there, and the next song is fetched near the end of the current one, so a skip
//! wastes nothing. The app also asks for smaller covers. Saved songs are never affected:
//! they are always the best quality.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use music_core::{AudioPreference, Error, Feature, Result, TrackId};
use serde::{Deserialize, Serialize};

use crate::{Engine, lock};

const KEY: &str = "data_saver";

/// Between YouTube's small Opus version (about 70 kbps) and its best (about 160 kbps),
/// with room for songs whose average runs high.
pub const SAVER_MAX_KBPS: u32 = 96;
/// While saving data, the next song is fetched when this much of the current one is left.
pub const LATE_PRELOAD_MS: u64 = 40_000;

/// When to save data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSaverMode {
    /// Always the best quality.
    #[default]
    Off,
    /// Only on mobile data or another connection the system counts as limited.
    MobileData,
    Always,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    mode: DataSaverMode,
    wifi_only_saves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataSaver {
    pub mode: DataSaverMode,
    /// Songs, and what is saved with them, are fetched only on Wi-Fi. Separate from
    /// `mode`.
    pub wifi_only_saves: bool,
    /// Data is being saved right now.
    pub active: bool,
}

#[derive(Default)]
pub(crate) struct Runtime {
    stored: Mutex<Stored>,
    on_mobile_data: AtomicBool,
}

impl Engine {
    pub(crate) fn load_data_saver(&self) {
        match self.library().setting::<Stored>(KEY) {
            Ok(s) => *lock(&self.inner.data_saver.stored) = s.unwrap_or_default(),
            Err(e) => tracing::warn!(error = %e, "couldn't read the data saver setting"),
        }
    }

    pub fn data_saver(&self) -> DataSaver {
        if !self.has(Feature::DataSaver) {
            return DataSaver {
                mode: DataSaverMode::Off,
                wifi_only_saves: false,
                active: false,
            };
        }
        let s = *lock(&self.inner.data_saver.stored);
        DataSaver {
            mode: s.mode,
            wifi_only_saves: s.wifi_only_saves,
            active: match s.mode {
                DataSaverMode::Off => false,
                DataSaverMode::MobileData => self.on_mobile_data(),
                DataSaverMode::Always => true,
            },
        }
    }

    pub fn set_data_saver(&self, mode: DataSaverMode) -> Result<()> {
        self.change_data_saver(|s| s.mode = mode)
    }

    pub fn set_wifi_only_saves(&self, on: bool) -> Result<()> {
        let held = self.may_save_now().is_err();
        self.change_data_saver(|s| s.wifi_only_saves = on)?;
        if held && self.may_save_now().is_ok() {
            self.fetch_held_extras();
        }
        Ok(())
    }

    /// Tells the engine whether the device is on mobile data (or another limited
    /// connection). Devices that can't tell never call this and count as not.
    pub fn set_on_mobile_data(&self, on: bool) {
        let held = self.may_save_now().is_err();
        self.with_quality_change(|| {
            self.inner
                .data_saver
                .on_mobile_data
                .store(on, Ordering::Relaxed);
        });
        if held && self.may_save_now().is_ok() {
            self.fetch_held_extras();
        }
    }

    /// Fails with [`Error::NeedsWifi`] when the listener saves songs only on Wi-Fi and
    /// the device is on mobile data. Checked before a save starts and while it runs.
    pub fn may_save_now(&self) -> Result<()> {
        if self.data_saver().wifi_only_saves && self.on_mobile_data() {
            return Err(Error::NeedsWifi);
        }
        Ok(())
    }

    fn on_mobile_data(&self) -> bool {
        self.inner.data_saver.on_mobile_data.load(Ordering::Relaxed)
    }

    fn change_data_saver(&self, change: impl FnOnce(&mut Stored)) -> Result<()> {
        if !self.has(Feature::DataSaver) {
            return Err(Error::unsupported("data saver"));
        }
        self.with_quality_change(|| {
            let mut s = lock(&self.inner.data_saver.stored);
            let mut next = *s;
            change(&mut next);
            self.library().set_setting(KEY, &next)?;
            *s = next;
            Ok(())
        })
    }

    /// Runs `change`; if it turned saving on or off, looks the next song up again in the
    /// right quality. The song playing now goes on as it is.
    fn with_quality_change<T>(&self, change: impl FnOnce() -> T) -> T {
        let before = self.data_saver().active;
        let out = change();
        if self.data_saver().active != before {
            self.drop_preload();
            self.sync_preload();
        }
        out
    }

    /// The quality to stream in now. Saving a song doesn't use this.
    pub(crate) fn streaming_preference(&self) -> AudioPreference {
        let mut pref = lock(&self.inner.pref).clone();
        if self.data_saver().active {
            let cap = pref.max_bitrate_kbps.unwrap_or(SAVER_MAX_KBPS);
            pref.max_bitrate_kbps = Some(cap.min(SAVER_MAX_KBPS));
        }
        pref
    }

    /// While saving data: a copy of `id` the cache already holds in full, whatever its
    /// quality.
    pub(crate) async fn copy_without_network(&self, id: &TrackId) -> Option<std::path::PathBuf> {
        if !self.data_saver().active {
            return None;
        }
        self.inner.media.complete_copy(id).await
    }

    /// Whether the next song may be fetched now. `position_ms` is in the current song.
    pub(crate) fn may_preload(&self, position_ms: u64) -> bool {
        if !self.data_saver().active {
            return true;
        }
        let length = lock(&self.inner.queue)
            .current()
            .and_then(|e| e.track.duration_ms);
        // An unknown length can't be waited out.
        length.is_none_or(|l| position_ms.saturating_add(LATE_PRELOAD_MS) >= l)
    }
}
