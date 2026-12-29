//! The threads Audible work runs on.

use std::future::Future;
use std::sync::LazyLock;

use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

use crate::error::BridgeError;

static RUNTIME: LazyLock<std::io::Result<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("audible")
        .enable_all()
        .build()
});

/// Stops the task when the app no longer waits for it.
struct Task<T>(JoinHandle<T>);

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `work` away from the app's threads. A panic comes back as an error.
pub(crate) async fn run<T: Send + 'static>(
    work: impl Future<Output = Result<T, BridgeError>> + Send + 'static,
) -> Result<T, BridgeError> {
    let runtime = RUNTIME
        .as_ref()
        .map_err(|error| BridgeError::Other(error.to_string()))?;
    let mut task = Task(runtime.spawn(work));
    (&mut task.0).await.unwrap_or_else(|_| {
        Err(BridgeError::Other(
            "the Audible client stopped unexpectedly".into(),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_panic_comes_back_as_an_error() {
        let result = run::<()>(async { panic!("boom") }).await;
        assert!(matches!(result, Err(BridgeError::Other(_))));
    }

    #[tokio::test]
    async fn work_stops_when_nobody_waits_for_it() {
        let (alive, mut dropped) = tokio::sync::mpsc::channel::<()>(1);
        let work = run(async move {
            let _alive = alive;
            std::future::pending::<()>().await;
            Ok(())
        });
        let waited = tokio::time::timeout(std::time::Duration::from_millis(50), work).await;
        assert!(waited.is_err());
        assert_eq!(dropped.recv().await, None);
    }
}
