//! Doing what takes many seconds, such as checks and filling areas, without anyone noticing.

use std::panic::{AssertUnwindSafe, catch_unwind};

use gpui::{Context, Priority, Task};

use crate::workspace::Workspace;

/// Does something slow behind everything else. `None` if it hit a fault, which must not take down the design.
pub(crate) fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    cx: &Context<Workspace>,
) -> Task<Option<T>> {
    #[cfg(test)]
    if std::env::var_os("TRY_THREADS").is_some() {
        // The window without a screen does what is in the background before its next picture, so that nobody would see
        // it on its way.
        let (tell, told) = async_channel::bounded(1);
        std::thread::spawn(move || tell.send_blocking(catch_unwind(AssertUnwindSafe(work)).ok()));
        return cx
            .background_executor()
            .spawn(async move { told.recv().await.ok().flatten() });
    }
    let guarded = async move { catch_unwind(AssertUnwindSafe(work)).ok() };
    cx.background_executor().spawn_with_priority(Priority::Low, guarded)
}

/// Leaves cores for the window and for whatever else the user is doing.
pub(crate) fn on_few_cores<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let threads = rayon::current_num_threads().saturating_sub(2).max(1);
    match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        Ok(pool) => pool.install(work),
        Err(_) => work(),
    }
}
