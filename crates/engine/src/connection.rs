//! Whether the device has a network, as far as the app can tell. The system tells the
//! Flutter app, which tells the engine.

use std::time::Duration;

use music_core::{Feature, NetworkHint, PlaybackState};

use crate::{Engine, lock, now_unix_ms, runtime};

/// A song the last network was refused for starts by itself on the next one, if that comes
/// this soon. Later it would be a surprise.
pub const BLOCKED_SONG_WAITS: Duration = Duration::from_secs(5 * 60);
/// A network that just came up often isn't usable yet.
const SETTLES: Duration = Duration::from_millis(1_500);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Connection {
    /// `None`: nobody knows (some computers), so nothing waits for it.
    pub online: Option<bool>,
    /// For reports: `Wi-Fi`, `mobile data + VPN`.
    pub kind: String,
    /// Tells one network from another of the same kind. Only ever compared.
    pub id: String,
}

impl Connection {
    /// Certainly no network. One without internet behind it doesn't count: the system's
    /// check for that fails on some networks that work.
    pub fn is_offline(&self) -> bool {
        self.online == Some(false)
    }
}

impl Engine {
    /// The device's network changed. A song waiting for its next try gets it now.
    pub fn set_connection(&self, c: Connection) {
        let changed = self.inner.connection.send_if_modified(|now| {
            let differs = *now != c;
            *now = c.clone();
            differs
        });
        if changed {
            let state = match c.online {
                Some(false) => "lost",
                Some(true) => "there",
                None => "unknown",
            };
            self.step("connection", &format!("network {state} ({})", c.kind));
            let kind = &c.kind;
            self.inner.registry.hint(NetworkHint::Changed { kind });
            if self.has(Feature::BlockedNetworks)
                && c.online != Some(false)
                && self.blocked_song().is_some()
            {
                self.play_blocked_song();
            }
        }
    }

    /// The provider refused the network before this one. This one may do.
    fn play_blocked_song(&self) {
        let (me, stopped) = (self.clone(), self.blocked_song());
        runtime::spawn(async move {
            tokio::time::sleep(SETTLES).await;
            // Not if the listener did something meanwhile.
            if me.blocked_song() == stopped && !me.connection().is_offline() {
                me.step("playback", "another network; trying the refused song again");
                me.resume();
            }
        });
    }

    /// When the current song stopped because the network was refused, if it still waits.
    fn blocked_song(&self) -> Option<u64> {
        let p = lock(&self.inner.play);
        let at = p
            .blocked_at
            .filter(|_| p.state == PlaybackState::Error && p.wants_playing)?;
        let waited = now_unix_ms().checked_sub(at)?;
        (waited <= BLOCKED_SONG_WAITS.as_millis() as u64).then_some(at)
    }

    pub fn connection(&self) -> Connection {
        self.inner.connection.borrow().clone()
    }
}
