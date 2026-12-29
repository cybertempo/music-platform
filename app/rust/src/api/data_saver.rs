//! Data saver (`dataSaver` in the UI contract), and saving songs only on Wi-Fi.

use music_engine::DataSaverMode;

use super::commands::on_engine;
use super::dto::BridgeError;
use super::engine::engine;

/// When to save data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSaverModeDto {
    Off,
    /// On mobile data, or another connection the system counts as limited.
    MobileData,
    Always,
}

#[derive(Debug, Clone)]
pub struct DataSaverDto {
    pub mode: DataSaverModeDto,
    /// Songs are saved for offline use only on Wi-Fi.
    pub wifi_only_saves: bool,
    /// Data is being saved right now.
    pub active: bool,
}

#[flutter_rust_bridge::frb(sync)]
pub fn data_saver() -> Result<DataSaverDto, BridgeError> {
    let s = engine()?.data_saver();
    Ok(DataSaverDto {
        mode: match s.mode {
            DataSaverMode::Off => DataSaverModeDto::Off,
            DataSaverMode::MobileData => DataSaverModeDto::MobileData,
            DataSaverMode::Always => DataSaverModeDto::Always,
        },
        wifi_only_saves: s.wifi_only_saves,
        active: s.active,
    })
}

pub async fn set_data_saver(mode: DataSaverModeDto) -> Result<(), BridgeError> {
    on_engine(move |e| async move {
        e.set_data_saver(match mode {
            DataSaverModeDto::Off => DataSaverMode::Off,
            DataSaverModeDto::MobileData => DataSaverMode::MobileData,
            DataSaverModeDto::Always => DataSaverMode::Always,
        })
    })
    .await
}

pub async fn set_wifi_only_saves(on: bool) -> Result<(), BridgeError> {
    on_engine(move |e| async move { e.set_wifi_only_saves(on) }).await
}

/// The device moved to mobile data (or another limited connection), or off it.
pub async fn set_on_mobile_data(on: bool) -> Result<(), BridgeError> {
    on_engine(move |e| async move {
        e.set_on_mobile_data(on);
        Ok(())
    })
    .await
}
