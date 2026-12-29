//! The MCP's own database sessions, one per connection: opened on the first call, kept while in use and closed when
//! idle.

use std::time::{Duration, Instant};

use crate::domain::LoginPrivileges;
use crate::sessions::{Login, SessionError};

use super::outcome::Refusal;
use super::{McpService, McpSession};

/// An MCP session unused this long is closed.
pub(super) const IDLE_SESSION: Duration = Duration::from_secs(5 * 60);

impl McpService {
    /// Closes the MCP session of `connection_id`, so the next call connects with the saved config again
    /// (after the connection was edited or deleted).
    pub async fn forget_session(&self, connection_id: &str) {
        let Some(open) = self.open.lock().await.remove(connection_id) else {
            return;
        };
        // Already gone when the connection was deleted; nothing to report.
        let _ = self.pool.close(&open.session_id).await;
    }

    /// What the login agents use on `connection_id` may do (the separate MCP user, or the connection's own),
    /// read on the MCP's own session so it is the login every tool call gets. `None` for an engine without
    /// logins.
    pub async fn login_privileges(
        &self,
        connection_id: &str,
    ) -> Result<Option<LoginPrivileges>, SessionError> {
        let session_id = self.session_for(connection_id).await?;
        match self.catalog.login_privileges(&session_id).await {
            Err(SessionError::SessionNotFound { .. }) => {
                self.open.lock().await.remove(connection_id);
                let session_id = self.session_for(connection_id).await?;
                self.catalog.login_privileges(&session_id).await
            }
            other => other,
        }
    }

    /// Closes the sessions no call used for [`IDLE_SESSION`]. Called periodically.
    pub async fn close_idle_sessions(&self) {
        let idle: Vec<String> = {
            let mut open = self.open.lock().await;
            let ids: Vec<String> = open
                .iter()
                .filter(|(_, session)| session.last_used.elapsed() >= IDLE_SESSION)
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter()
                .filter_map(|id| open.remove(id))
                .map(|session| session.session_id)
                .collect()
        };
        for session_id in idle {
            let _ = self.pool.close(&session_id).await;
        }
    }

    /// Runs `op` on the MCP session of `connection_id`, opening it first if needed. A session closed under it
    /// (the user deleted or edited the connection, or Oxbow closed it) is opened again once.
    pub(super) async fn with_session<T, F, Fut>(
        &self,
        connection_id: &str,
        op: F,
    ) -> Result<T, Refusal>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<T, SessionError>>,
    {
        let session_id = self.session_for(connection_id).await?;
        match op(session_id).await {
            Err(SessionError::SessionNotFound { .. }) => {
                self.open.lock().await.remove(connection_id);
                let session_id = self.session_for(connection_id).await?;
                Ok(op(session_id).await?)
            }
            other => Ok(other?),
        }
    }

    pub(super) async fn session_for(&self, connection_id: &str) -> Result<String, SessionError> {
        // Read on every call, so a session never outlives a change of the MCP user, even one made while it
        // was being opened.
        let login = self
            .access
            .settings()
            .user(connection_id)
            .map(|user| Login {
                user: user.user.clone(),
                secret_ref: user.secret_ref.clone(),
            });
        let stale = {
            let mut open = self.open.lock().await;
            match open.get_mut(connection_id) {
                Some(session) if session.login == login => {
                    session.last_used = Instant::now();
                    return Ok(session.session_id.clone());
                }
                Some(_) => open.remove(connection_id),
                None => None,
            }
        };
        if let Some(stale) = stale {
            let _ = self.pool.close(&stale.session_id).await;
        }
        // Opened without the lock: connecting can wait on the network or a Keychain dialog, and calls on other
        // connections must not wait with it.
        let session_id = self.pool.open_as(connection_id, login.clone()).await?;
        let mut open = self.open.lock().await;
        if let Some(existing) = open
            .get(connection_id)
            .filter(|existing| existing.login == login)
        {
            // Another call opened one meanwhile; keep that one.
            let existing = existing.session_id.clone();
            drop(open);
            let _ = self.pool.close(&session_id).await;
            return Ok(existing);
        }
        let replaced = open.insert(
            connection_id.to_owned(),
            McpSession {
                session_id: session_id.clone(),
                login,
                last_used: Instant::now(),
            },
        );
        drop(open);
        // One a call opened meanwhile with the login from before a change.
        if let Some(replaced) = replaced {
            let _ = self.pool.close(&replaced.session_id).await;
        }
        Ok(session_id)
    }

    /// Awaits `statement` with `request_key` registered as running on `connection_id`, so a client's cancel
    /// reaches the server meanwhile.
    pub(super) async fn cancellable<T>(
        &self,
        request_key: &str,
        connection_id: &str,
        statement: impl Future<Output = T>,
    ) -> T {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(request_key.to_owned(), connection_id.to_owned());
        let output = statement.await;
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(request_key);
        output
    }
}
