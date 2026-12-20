//! Stand-in for crates/engine: a plain workspace crate with no FRB dependency
//! that owns its own tokio runtime, as the v2 spec requires.
use std::sync::OnceLock;
use std::time::Duration;

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn runtime() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

pub fn greet(name: &str) -> String {
    format!("Hello, {name}! (from spike-core)")
}

/// Emits `n` ticks, 10 ms apart, from the engine's own runtime. Stands in for
/// the PlayerCommand stream that Rust will push to Dart.
pub fn ticks(n: u32, mut emit: impl FnMut(u32) -> bool + Send + 'static) {
    runtime().spawn(async move {
        for i in 0..n {
            tokio::time::sleep(Duration::from_millis(10)).await;
            if !emit(i) {
                break;
            }
        }
    });
}

/// Async work on the engine runtime, awaited from the bridge.
pub async fn add_later(a: i64, b: i64) -> i64 {
    runtime()
        .spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            a + b
        })
        .await
        .expect("join")
}

#[cfg(test)]
mod tests {
    #[test]
    fn add() {
        assert_eq!(super::runtime().block_on(super::add_later(2, 3)), 5);
    }
}
