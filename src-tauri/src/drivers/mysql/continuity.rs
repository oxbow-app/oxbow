//! Health check and carried-over state of a MySQL session, for the session service's reconnect.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use mysql_async::prelude::Queryable;

use crate::domain::DriverError;
use crate::drivers::{PING_TIMEOUT, SessionContinuity, SessionSnapshot};

use super::errors::{self, Phase};
use super::session::MySqlSession;

#[async_trait]
impl SessionContinuity for MySqlSession {
    /// `COM_PING`. mysql_async only notices a closed socket when it uses it, so this always takes a round
    /// trip.
    async fn ping(&self) -> Result<(), DriverError> {
        let mut conn = self.conn.lock().await;
        match tokio::time::timeout(PING_TIMEOUT, conn.ping()).await {
            Ok(result) => result.map_err(|error| errors::map_error(&error, Phase::Session)),
            Err(_elapsed) => Err(DriverError::ConnectionLost {
                message: format!(
                    "the server did not answer within {} seconds",
                    PING_TIMEOUT.as_secs()
                ),
            }),
        }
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
            transaction_failed: false,
        }
    }

    /// Sets `time_zone` again when the lost session had another one. Other session variables are not
    /// carried over.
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
        let mut conn = self.conn.lock().await;
        conn.exec_drop("SET time_zone = ?", (time_zone,))
            .await
            .map_err(|error| errors::map_error(&error, Phase::Session))?;
        self.refresh_settings(&mut conn).await;
        Ok(())
    }
}
