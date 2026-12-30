//! Whether the device has a network, as far as the app can tell. The system tells the
//! Flutter app, which tells the engine.

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Connection {
    /// `None`: nobody knows (some computers), so nothing waits for it.
    pub online: Option<bool>,
    /// For reports: `Wi-Fi`, `mobile data + VPN`.
    pub kind: String,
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
        }
    }

    pub fn connection(&self) -> Connection {
        self.inner.connection.borrow().clone()
    }
}
