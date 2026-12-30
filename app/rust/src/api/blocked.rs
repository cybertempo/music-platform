//! Networks YouTube refuses: how long this one is left alone, and whether songs may come
//! over mobile data meanwhile. The work is done in `resolver-guard`.

use std::sync::{Arc, LazyLock};

use music_core::StreamResolver;
use music_engine::{Engine, runtime};
use resolver_guard::{Control, Guard};

use super::dto::BridgeError;
use super::engine::engine;
use crate::frb_generated::StreamSink;

static CONTROL: LazyLock<Control> = LazyLock::new(Control::default);

/// Library setting: the listener allowed mobile data.
const MOBILE_KEY: &str = "blocked_networks.mobile_data";

pub(crate) fn guard(resolver: impl StreamResolver) -> Guard {
    Guard::new(
        Arc::new(resolver),
        Some(Arc::new(super::host::HostMobileData)),
        CONTROL.clone(),
    )
}

/// Off if it can't be read: mobile data can cost money.
pub(crate) fn restore(engine: &Engine) {
    let on = engine.library().setting::<bool>(MOBILE_KEY);
    CONTROL.allow_mobile(on.ok().flatten().unwrap_or(false));
}

#[derive(Debug, Clone, Copy)]
pub struct BlockedNetworkDto {
    /// This network was refused, and is asked again from then on (ms since 1970).
    pub ask_again_at: Option<i64>,
    /// The last song came over mobile data because of that.
    pub over_mobile: bool,
}

/// How it is now, and every change.
pub fn blocked_network_events(sink: StreamSink<BlockedNetworkDto>) {
    let mut rx = CONTROL.status();
    runtime::spawn(async move {
        loop {
            let now = *rx.borrow_and_update();
            let dto = BlockedNetworkDto {
                ask_again_at: now.ask_again_at.map(|t| t as i64),
                over_mobile: now.over_mobile,
            };
            if sink.add(dto).is_err() || rx.changed().await.is_err() {
                break;
            }
        }
    });
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_data_when_blocked() -> bool {
    CONTROL.mobile_allowed()
}

/// Kept for the next start.
#[flutter_rust_bridge::frb(sync)]
pub fn set_mobile_data_when_blocked(on: bool) -> Result<(), BridgeError> {
    engine()?.library().set_setting(MOBILE_KEY, &on)?;
    CONTROL.allow_mobile(on);
    Ok(())
}
