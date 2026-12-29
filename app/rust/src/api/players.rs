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
/// before making a player.
pub fn close_leftover_players() {
    crate::players::silence();
    crate::players::close();
}
