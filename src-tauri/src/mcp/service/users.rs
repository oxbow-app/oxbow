//! The separate login agents use on a connection: setting it, and creating a read-only one.

use std::sync::Arc;

use crate::admin::{AdminScript, run_script};
use crate::domain::DriverError;
use crate::mcp::access::{AccessStoreError, McpSettings};
use crate::mcp::read_only_user::{
    PASSWORD_PLACEHOLDER, ReadOnlyUserError, generate_password, read_only_user_script,
};
use crate::sessions::SessionError;

use super::McpService;

/// Why a read-only login could not be previewed or created.
#[derive(Debug, thiserror::Error)]
pub enum CreateUserError {
    #[error(transparent)]
    Script(#[from] ReadOnlyUserError),
    #[error("No saved connection `{0}`.")]
    NotFound(String),
    #[error("Could not read the saved connections: {0}")]
    Store(String),
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error(transparent)]
    Driver(#[from] DriverError),
    #[error(transparent)]
    Settings(#[from] AccessStoreError),
}

/// Runs `op` on a blocking thread: it may wait on a Keychain dialog, which must not stall a runtime worker.
pub(super) async fn blocking<T: Send + 'static>(op: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(op)
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

impl McpService {
    /// Makes the MCP's sessions on `connection_id` log in as `user` with `password` (empty: none) instead of
    /// the connection's own user, and closes the open one so the next call logs in as `user`.
    pub async fn set_user(
        &self,
        connection_id: &str,
        user: String,
        password: String,
    ) -> Result<McpSettings, AccessStoreError> {
        let (access, secrets) = (Arc::clone(&self.access), Arc::clone(&self.secrets));
        let id = connection_id.to_owned();
        let settings = blocking(move || access.set_user(&*secrets, &id, &user, &password)).await?;
        self.forget_session(connection_id).await;
        Ok(settings)
    }

    /// Goes back to the connection's own user on `connection_id`, deleting the MCP user's password, and
    /// closes the open session.
    pub async fn clear_user(&self, connection_id: &str) -> Result<McpSettings, AccessStoreError> {
        let (access, secrets) = (Arc::clone(&self.access), Arc::clone(&self.secrets));
        let id = connection_id.to_owned();
        let settings = blocking(move || access.clear_user(&*secrets, &id)).await?;
        self.forget_session(connection_id).await;
        Ok(settings)
    }

    /// The statements that would create a read-only login named `user` on `connection_id`, with the password
    /// hidden; read with the connection's own login, which is the one that would run them.
    pub async fn preview_read_only_user(
        &self,
        connection_id: &str,
        user: &str,
    ) -> Result<Vec<String>, CreateUserError> {
        let (session_id, script) = self
            .read_only_user_script(connection_id, user, PASSWORD_PLACEHOLDER)
            .await?;
        let _ = self.pool.close(&session_id).await;
        Ok(script.statements)
    }

    /// Creates a login named `user` on `connection_id` that can only read, with the connection's own login and a
    /// generated password, and makes it the MCP user there (the password goes to the Keychain).
    pub async fn create_read_only_user(
        &self,
        connection_id: &str,
        user: &str,
    ) -> Result<McpSettings, CreateUserError> {
        let password = generate_password()?;
        let (session_id, script) = self
            .read_only_user_script(connection_id, user, &password)
            .await?;
        let ran = match self.pool.exclusive(&session_id).await {
            Ok(exclusive) => run_script(&*exclusive.session, &script)
                .await
                .map_err(CreateUserError::from),
            Err(error) => Err(error.into()),
        };
        let _ = self.pool.close(&session_id).await;
        ran?;
        Ok(self
            .set_user(connection_id, user.to_owned(), password)
            .await?)
    }

    /// A session of `connection_id` with its own login, and the script for `user` built from what it reads: the
    /// current database and the schemas (MySQL: databases) the login sees.
    pub(super) async fn read_only_user_script(
        &self,
        connection_id: &str,
        user: &str,
        password: &str,
    ) -> Result<(String, AdminScript), CreateUserError> {
        let config = self
            .connections
            .get(connection_id)
            .map_err(|error| CreateUserError::Store(error.to_string()))?
            .ok_or_else(|| CreateUserError::NotFound(connection_id.to_owned()))?;
        // Checked before connecting: a bad name or SQLite needs no session.
        read_only_user_script(config.engine, user, password, "", &[])?;
        let session_id = self.pool.open(connection_id).await?;
        let read = async {
            let databases = self.catalog.list_databases(&session_id).await?;
            let tree = self.catalog.schema(&session_id).await?;
            Ok::<_, SessionError>((databases, tree))
        }
        .await;
        let (databases, tree) = match read {
            Ok(read) => read,
            Err(error) => {
                let _ = self.pool.close(&session_id).await;
                return Err(error.into());
            }
        };
        let database = databases
            .into_iter()
            .find(|database| database.is_current)
            .map(|database| database.name)
            .or_else(|| config.database.clone())
            .unwrap_or_default();
        let schemas: Vec<String> = tree.schemas.into_iter().map(|schema| schema.name).collect();
        let script = read_only_user_script(config.engine, user, password, &database, &schemas)?;
        Ok((session_id, script))
    }
}
