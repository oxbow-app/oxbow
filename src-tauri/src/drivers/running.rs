//! Whether a session is running a statement, so `cancel` with nothing running sends nothing.
//!
//! Both engines cancel from a second connection, asynchronously: a cancel sent while the session is idle
//! can land on the next statement instead of being ignored. Not sending one is the only reliable no-op.

use std::sync::atomic::{AtomicBool, Ordering};

/// The session's flag. `start` sets it until the returned guard drops.
#[derive(Debug, Default)]
pub(crate) struct RunningFlag(AtomicBool);

impl RunningFlag {
    /// Marks a statement as running until the guard is dropped, also when the `execute` future is dropped.
    pub(crate) fn start(&self) -> Running<'_> {
        self.0.store(true, Ordering::SeqCst);
        Running(&self.0)
    }

    pub(crate) fn is_running(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

pub(crate) struct Running<'a>(&'a AtomicBool);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::RunningFlag;

    #[test]
    fn the_flag_is_set_while_the_guard_lives() {
        let flag = RunningFlag::default();

        let running = flag.start();
        assert!(flag.is_running());
        drop(running);

        assert!(!flag.is_running());
    }
}
