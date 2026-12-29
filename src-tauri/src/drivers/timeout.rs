//! What both engines share about the query timeout: telling a timeout from a user cancel, and the value
//! the server variables take.
//!
//! The server reports a timeout and a cancel the same way (PostgreSQL SQLSTATE 57014, MySQL error 1317 or
//! 3024), so the driver decides from what it knows: a statement that ended "cancelled" while a timeout was
//! armed and nobody called `cancel` ran out of time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::domain::DriverError;

/// The largest timeout, in milliseconds, both engines' variables accept (PostgreSQL's `statement_timeout`
/// is a 32-bit integer).
const MAX_MILLIS: u128 = i32::MAX as u128;

/// Whether `cancel` was called since the current statement began.
#[derive(Debug, Default)]
pub(crate) struct CancelRequest(AtomicBool);

impl CancelRequest {
    /// Forgets an earlier cancel; called when a statement starts.
    pub(crate) fn clear(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    /// Notes that someone asked to cancel the running statement.
    pub(crate) fn mark(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(crate) fn was_requested(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// `timeout` in milliseconds for a server variable, at least 1 (0 means "no limit" there) and within what
/// the variables accept.
pub(crate) fn server_millis(timeout: Duration) -> u64 {
    u64::try_from(timeout.as_millis().clamp(1, MAX_MILLIS)).unwrap_or(u64::MAX)
}

/// Turns the "cancelled" a timeout produces into [`DriverError::TimedOut`]. Anything else, and a cancel the
/// user asked for, stays as it is.
pub(crate) fn classify_interrupt<T>(
    result: Result<T, DriverError>,
    timeout: Option<Duration>,
    cancel: &CancelRequest,
) -> Result<T, DriverError> {
    match (result, timeout) {
        (Err(DriverError::Cancelled), Some(timeout)) if !cancel.was_requested() => {
            Err(DriverError::TimedOut {
                seconds: timeout.as_secs(),
            })
        }
        (result, _) => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN: Option<Duration> = Some(Duration::from_secs(10));

    #[test]
    fn a_cancel_nobody_asked_for_under_a_timeout_is_a_timeout() {
        let cancel = CancelRequest::default();

        let result = classify_interrupt::<()>(Err(DriverError::Cancelled), TEN, &cancel);

        assert_eq!(result, Err(DriverError::TimedOut { seconds: 10 }));
    }

    #[test]
    fn a_requested_cancel_stays_a_cancel() {
        let cancel = CancelRequest::default();
        cancel.mark();

        let result = classify_interrupt::<()>(Err(DriverError::Cancelled), TEN, &cancel);

        assert_eq!(result, Err(DriverError::Cancelled));
    }

    #[test]
    fn without_a_timeout_a_cancel_stays_a_cancel() {
        let result =
            classify_interrupt::<()>(Err(DriverError::Cancelled), None, &CancelRequest::default());

        assert_eq!(result, Err(DriverError::Cancelled));
    }

    #[test]
    fn other_results_pass_through() {
        let cancel = CancelRequest::default();

        assert_eq!(classify_interrupt(Ok(1), TEN, &cancel), Ok(1));
        assert_eq!(
            classify_interrupt::<()>(Err(DriverError::SinkClosed), TEN, &cancel),
            Err(DriverError::SinkClosed)
        );
    }

    #[test]
    fn clearing_forgets_an_earlier_cancel() {
        let cancel = CancelRequest::default();
        cancel.mark();
        cancel.clear();

        assert!(!cancel.was_requested());
    }

    #[test]
    fn server_millis_is_at_least_one_and_fits_the_variables() {
        assert_eq!(server_millis(Duration::from_secs(5)), 5000);
        assert_eq!(server_millis(Duration::from_micros(10)), 1);
        assert_eq!(
            server_millis(Duration::from_secs(10_000_000)),
            i32::MAX as u64
        );
    }
}
