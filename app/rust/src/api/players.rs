//! Which native players Dart has open, see [`crate::players`].

/// A player was made. `handle` is the address of its `mpv_handle`.
#[flutter_rust_bridge::frb(sync)]
pub fn player_opened(handle: i64) {
    crate::players::opened(handle);
}

/// Dart is about to close this player itself.
#[flutter_rust_bridge::frb(sync)]
pub fn player_closing(handle: i64) {
    crate::players::closing(handle);
}

/// Closes what an earlier Flutter engine in this process left behind. Call it at start,
/// before making a player. They can't call into Dart any more when this returns. Closing
/// them waits for their threads and connections, so the app's start doesn't wait for that.
pub fn close_leftover_players() {
    crate::players::silence();
    std::thread::spawn(crate::players::close);
}
