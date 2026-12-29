//! Health check and carried-over state of a PostgreSQL session, for the session service's reconnect.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use async_trait::async_trait;

use crate::domain::DriverError;
use crate::drivers::{PING_TIMEOUT, SessionContinuity, SessionSnapshot};

use super::errors::{self, Phase};
use super::session::PostgresSession;

#[async_trait]
impl SessionContinuity for PostgresSession {
    /// The connection task ends as soon as the socket closes (a terminated backend, a server restart), so
    /// `is_closed` answers without a round trip; otherwise an empty query checks that the server answers.
    async fn ping(&self) -> Result<(), DriverError> {
        if self.is_known_closed() {
            return Err(DriverError::ConnectionLost {
                message: "the server closed the connection".into(),
            });
        }
        match tokio::time::timeout(PING_TIMEOUT, self.client.simple_query("")).await {
            Ok(result) => result
                .map(|_| ())
                .map_err(|error| errors::map_error(&error, Phase::Session)),
            Err(_elapsed) => Err(DriverError::ConnectionLost {
                message: format!(
                    "the server did not answer within {} seconds",
                    PING_TIMEOUT.as_secs()
                ),
            }),
        }
    }

    fn is_known_closed(&self) -> bool {
        self.client.is_closed()
    }

    fn snapshot(&self) -> SessionSnapshot {
        let settings = self
            .settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        SessionSnapshot {
            database: settings.database,
            time_zone: settings.time_zone,
            in_transaction: self.in_transaction.load(Ordering::SeqCst),
            transaction_failed: self.transaction_failed.load(Ordering::SeqCst),
        }
    }

    /// Sets `TimeZone` again when the lost session had another one (a `SET TIME ZONE` the user ran). Other
    /// settings (`search_path`, `SET` of any other parameter) are not carried over.
    async fn restore(&self, snapshot: &SessionSnapshot) -> Result<(), DriverError> {
        let Some(time_zone) = snapshot.time_zone.as_deref() else {
            return Ok(());
        };
        let current = self
            .settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .time_zone
            .clone();
        if current.as_deref() == Some(time_zone) {
            return Ok(());
        }
        self.client
            .execute("SELECT set_config('TimeZone', $1, false)", &[&time_zone])
            .await
            .map_err(|error| errors::map_error(&error, Phase::Session))?;
        self.refresh_zone().await;
        Ok(())
    }
}
