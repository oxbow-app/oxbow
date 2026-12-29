//! The row counts running now, each on a connection of its own, so Stop can reach one by its id and closing
//! a session can stop its counts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures_util::future::BoxFuture;

use crate::domain::DriverError;
use crate::drivers::Session;

use super::pool::{SessionResource, cancel_quietly};

/// One running count. `connection` is `None` while it connects; a cancel then only marks it, and the count
/// stops once connected, before sending anything.
struct RunningCount {
    session_id: String,
    connection: Option<Arc<dyn Session>>,
    cancelled: bool,
}

#[derive(Default)]
pub(super) struct RunningCounts {
    counts: Mutex<HashMap<String, RunningCount>>,
}

impl RunningCounts {
    /// Registers the count `count_id` of `session_id`; it stays listed until the ticket is dropped. An id
    /// already running is refused: the frontend makes a new one per count.
    pub(super) fn begin(
        &self,
        count_id: &str,
        session_id: &str,
    ) -> Result<CountTicket<'_>, DriverError> {
        let mut counts = self.lock();
        if counts.contains_key(count_id) {
            return Err(DriverError::Query {
                message: format!("a row count with id {count_id} is already running"),
                code: None,
            });
        }
        counts.insert(
            count_id.to_owned(),
            RunningCount {
                session_id: session_id.to_owned(),
                connection: None,
                cancelled: false,
            },
        );
        Ok(CountTicket {
            counts: self,
            count_id: count_id.to_owned(),
        })
    }

    /// Marks the count cancelled and returns its connection, if it has one yet, for the caller to cancel
    /// on the server. An unknown or finished id is fine: there is nothing to stop.
    pub(super) fn cancel(&self, count_id: &str) -> Option<Arc<dyn Session>> {
        let mut counts = self.lock();
        let count = counts.get_mut(count_id)?;
        count.cancelled = true;
        count.connection.clone()
    }

    /// [`RunningCounts::cancel`] for every count of `session_id`.
    pub(super) fn cancel_for_session(&self, session_id: &str) -> Vec<Arc<dyn Session>> {
        self.lock()
            .values_mut()
            .filter(|count| count.session_id == session_id)
            .filter_map(|count| {
                count.cancelled = true;
                count.connection.clone()
            })
            .collect()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, RunningCount>> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A registered count; dropping it forgets the count.
pub(super) struct CountTicket<'a> {
    counts: &'a RunningCounts,
    count_id: String,
}

impl CountTicket<'_> {
    /// Hands the count its connection, so a cancel from now on reaches the server. Fails with
    /// [`DriverError::Cancelled`] when the count was cancelled while it connected.
    pub(super) fn attach(&self, connection: Arc<dyn Session>) -> Result<(), DriverError> {
        let mut counts = self.counts.lock();
        let Some(count) = counts.get_mut(&self.count_id) else {
            return Err(DriverError::Cancelled);
        };
        if count.cancelled {
            return Err(DriverError::Cancelled);
        }
        count.connection = Some(connection);
        Ok(())
    }
}

impl Drop for CountTicket<'_> {
    fn drop(&mut self) {
        self.counts.lock().remove(&self.count_id);
    }
}

/// A session that closes or moves to another database stops its counts.
impl SessionResource for RunningCounts {
    fn release<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            for connection in self.cancel_for_session(session_id) {
                cancel_quietly(session_id, &*connection).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::fake::FakeSession;

    fn connection() -> Arc<dyn Session> {
        Arc::new(FakeSession::with_rows(1, 1))
    }

    #[test]
    fn a_count_cancelled_while_it_connects_stops_once_connected() {
        let counts = RunningCounts::default();
        let ticket = counts.begin("c1", "session-1").unwrap();

        assert!(counts.cancel("c1").is_none());

        assert_eq!(ticket.attach(connection()), Err(DriverError::Cancelled));
    }

    #[test]
    fn a_cancel_after_connecting_returns_the_connection_to_stop() {
        let counts = RunningCounts::default();
        let ticket = counts.begin("c1", "session-1").unwrap();
        ticket.attach(connection()).unwrap();

        assert!(counts.cancel("c1").is_some());
    }

    #[test]
    fn a_finished_count_is_forgotten() {
        let counts = RunningCounts::default();
        drop(counts.begin("c1", "session-1").unwrap());

        assert!(counts.cancel("c1").is_none());
        assert!(counts.begin("c1", "session-1").is_ok());
    }

    #[test]
    fn the_same_id_cannot_run_twice() {
        let counts = RunningCounts::default();
        let _ticket = counts.begin("c1", "session-1").unwrap();

        assert!(counts.begin("c1", "session-1").is_err());
    }

    #[test]
    fn closing_a_session_cancels_only_its_counts() {
        let counts = RunningCounts::default();
        let mine = counts.begin("c1", "session-1").unwrap();
        let other = counts.begin("c2", "session-2").unwrap();
        mine.attach(connection()).unwrap();
        other.attach(connection()).unwrap();

        assert_eq!(counts.cancel_for_session("session-1").len(), 1);
        assert!(other.attach(connection()).is_ok());
    }
}
