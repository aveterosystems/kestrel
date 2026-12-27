//! Work that a hostile file or a slow server could make last for ever.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

/// How often the user's wish to stop is looked at.
const LOOK: Duration = Duration::from_millis(20);
/// Forms inside of forms are read by functions that call themselves.
pub(crate) const STACK: usize = 64 << 20;

/// Why there is no result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unfinished {
    Stopped,
    TooLong,
    /// A fault in the reader.
    Failed,
}

/// Does something on a thread of its own and waits for it no longer than `most`. A thread can't be ended from outside,
/// so what it does needs limits as well; `stop` is set for it once nobody waits any more.
pub(crate) fn watched<T: Send + 'static>(
    most: Duration,
    stop: &AtomicBool,
    work: impl FnOnce(&AtomicBool) -> T + Send + 'static,
) -> Result<T, Unfinished> {
    let end = Instant::now() + most;
    let given_up = Arc::new(AtomicBool::new(false));
    let (send, done) = sync_channel(1);
    let seen = given_up.clone();
    let thread = thread::Builder::new().name("documents".to_owned()).stack_size(STACK);
    let started = thread.spawn(move || {
        let result = catch_unwind(AssertUnwindSafe(|| work(&seen)));
        // Nobody may be waiting any more.
        let _ = send.send(result.map_err(|_| Unfinished::Failed));
    });
    if started.is_err() {
        return Err(Unfinished::Failed);
    }
    loop {
        match done.recv_timeout(LOOK) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Err(Unfinished::Failed),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let is_late = Instant::now() > end;
        if is_late || stop.load(Ordering::Relaxed) {
            given_up.store(true, Ordering::Relaxed);
            return Err(if is_late {
                Unfinished::TooLong
            } else {
                Unfinished::Stopped
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_takes_too_long_or_fails_is_given_up() {
        let go_on = AtomicBool::new(false);
        let second = Duration::from_secs(1);
        assert_eq!(watched(second, &go_on, |_| 7), Ok(7));
        let endless = |given_up: &AtomicBool| {
            while !given_up.load(Ordering::Relaxed) {
                thread::sleep(LOOK);
            }
        };
        assert_eq!(watched(LOOK, &go_on, endless), Err(Unfinished::TooLong));
        assert_eq!(
            watched(second, &AtomicBool::new(true), endless),
            Err(Unfinished::Stopped)
        );
        let faulty = |_: &AtomicBool| std::panic::resume_unwind(Box::new(()));
        assert_eq!(watched::<()>(second, &go_on, faulty), Err(Unfinished::Failed));
    }
}
