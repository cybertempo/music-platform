use crate::frb_generated::StreamSink;

#[flutter_rust_bridge::frb(sync)]
pub fn greet(name: String) -> String {
    spike_core::greet(&name)
}

/// Async call: Dart awaits a future resolved on the engine's tokio runtime.
pub async fn add_later(a: i64, b: i64) -> i64 {
    spike_core::add_later(a, b).await
}

/// Rust -> Dart stream (the PlayerCommand / event-bus pattern).
pub fn tick_stream(sink: StreamSink<u32>, n: u32) {
    spike_core::ticks(n, move |i| sink.add(i).is_ok());
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}
