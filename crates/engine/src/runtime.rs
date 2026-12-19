//! The engine's own tokio runtime. Started lazily on first use, lives for the
//! life of the process. The FRB layer calls engine methods from its own threads
//! and uses [`block_on`]/[`spawn`] to enter this runtime.

use std::future::Future;
use std::sync::OnceLock;

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn handle() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("music-engine")
            .enable_all()
            .build()
            .expect("failed to start engine runtime")
    })
}

pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(fut)
}

/// Run a future to completion on the engine runtime from a non-async thread.
/// Must not be called from inside the runtime.
pub fn block_on<F: Future>(fut: F) -> F::Output {
    handle().block_on(fut)
}
