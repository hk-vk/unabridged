//! The background threads Audiobookshelf work runs on.

use std::future::Future;
use std::sync::LazyLock;

use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

use crate::error::AbsError;

static RUNTIME: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("audiobookshelf")
        .enable_all()
        .build()
});

struct Task<T>(JoinHandle<T>);

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `work` on the crate's runtime. Panics become [`AbsError::Other`].
pub(crate) async fn run<T: Send + 'static>(
    work: impl Future<Output = Result<T, AbsError>> + Send + 'static,
) -> Result<T, AbsError> {
    let runtime = RUNTIME.as_ref().map_err(|error| AbsError::Other {
        reason: error.to_string(),
    })?;
    let mut task = Task(runtime.spawn(work));
    (&mut task.0).await.unwrap_or_else(|_| {
        Err(AbsError::Other {
            reason: "the Audiobookshelf client stopped unexpectedly".into(),
        })
    })
}

/// Runs `work` synchronously on the shared Audiobookshelf runtime (for Rust callers).
pub fn block_on<F: Future>(work: F) -> Result<F::Output, AbsError> {
    let runtime = RUNTIME.as_ref().map_err(|error| AbsError::Other {
        reason: error.to_string(),
    })?;
    Ok(runtime.block_on(work))
}

/// Spawns a background task on the shared Audiobookshelf runtime.
pub fn spawn<F>(work: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    if let Ok(runtime) = RUNTIME.as_ref() {
        runtime.spawn(work);
    }
}
