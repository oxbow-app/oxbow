//! Server administration use cases: watching the server's sessions and stopping them, creating and dropping
//! databases, and listing and changing users and their privileges.
//!
//! The Processes and Users tabs work on a session of their own, opened beside the window's
//! ([`AdminService::open_session`]): refreshing the process list every few seconds, or cancelling a query,
//! must not wait behind a long statement in the editor. A database change opens one for the change alone,
//! since PostgreSQL refuses `CREATE DATABASE` inside the transaction the editor may have open.
//!
//! On a read-only connection everything here only reads: changing a database, a user or a privilege, and
//! cancelling or ending another session, are refused before any SQL is built.

use crate::domain::Row;
use crate::sessions::{CatalogReader, ExclusiveSession, SessionPool};

use super::builder::{Password, ReadableSchemas, database_script, user_script};
use super::dialect::AdminDialect;
use super::error::{AdminError, AdminRefusal};
use super::reads;
use super::rows::{flag, query_rows};
use super::script::run_script;
use super::types::{
    AdminOptions, DatabaseChange, ProcessList, ServerUser, UserChange, UserGrant, UserRef,
};
use crate::dialects::engine_dialect;

/// How a session should be stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopProcess {
    /// Stops the statement it runs; the session stays connected.
    CancelQuery,
    /// Ends the session, rolling back its open transaction.
    KillSession,
}

pub struct AdminService<'a> {
    pool: &'a SessionPool,
    catalog: &'a CatalogReader,
}

impl<'a> AdminService<'a> {
    pub fn new(pool: &'a SessionPool, catalog: &'a CatalogReader) -> Self {
        Self { pool, catalog }
    }

    /// Opens a session beside `session_id` for the Processes or Users tab and returns its id; the tab closes
    /// it with the other sessions.
    pub async fn open_session(&self, session_id: &str) -> Result<String, AdminError> {
        self.dialect(session_id)?;
        Ok(self.pool.open_beside(session_id).await?)
    }

    /// What the forms offer on `session_id`'s engine.
    pub fn options(&self, session_id: &str) -> Result<AdminOptions, AdminError> {
        Ok(self.dialect(session_id)?.options())
    }

    /// The server's sessions, except the one reading them.
    pub async fn processes(&self, session_id: &str) -> Result<ProcessList, AdminError> {
        let dialect = self.dialect(session_id)?;
        let reserved = self.pool.exclusive(session_id).await?;
        let rows = query_rows(&*reserved.session, dialect.processes_sql(), &[]).await?;
        let processes: Vec<_> = rows.iter().filter_map(reads::process).collect();
        let privileged = query_rows(&*reserved.session, dialect.sees_all_processes_sql(), &[])
            .await?
            .first()
            .and_then(|row| flag(row, 0))
            .unwrap_or(false);
        Ok(ProcessList {
            processes,
            sees_all: privileged,
        })
    }

    /// Cancels the query of server session `id`, or ends that session.
    pub async fn stop_process(
        &self,
        session_id: &str,
        id: i64,
        how: StopProcess,
    ) -> Result<(), AdminError> {
        let (dialect, reserved) = self.for_change(session_id).await?;
        let sql = match how {
            StopProcess::CancelQuery => dialect.cancel_sql(id),
            StopProcess::KillSession => dialect.kill_sql(id),
        };
        let rows = query_rows(&*reserved.session, &sql, &[]).await?;
        if rows.first().and_then(|row| flag(row, 0)) == Some(false) {
            return Err(AdminRefusal::ProcessEnded.into());
        }
        Ok(())
    }

    /// The statement `apply_database_change` would run.
    pub fn preview_database_change(
        &self,
        session_id: &str,
        change: &DatabaseChange,
    ) -> Result<Vec<String>, AdminError> {
        let dialect = self.dialect(session_id)?;
        Ok(database_script(dialect, change)?.statements)
    }

    /// Creates or drops a database, on a session opened for it beside `session_id`. The database the session is
    /// in, and the server's own databases, are never dropped.
    pub async fn apply_database_change(
        &self,
        session_id: &str,
        change: &DatabaseChange,
    ) -> Result<(), AdminError> {
        let dialect = self.dialect(session_id)?;
        self.refuse_if_read_only(session_id)?;
        let script = database_script(dialect, change)?;
        if let DatabaseChange::Drop { name } = change {
            self.check_droppable(session_id, name).await?;
        }
        let beside = self.pool.open_beside(session_id).await?;
        let ran = async {
            let reserved = self.pool.exclusive(&beside).await?;
            Ok::<_, AdminError>(run_script(&*reserved.session, &script).await?)
        }
        .await;
        if let Err(error) = self.pool.close(&beside).await {
            log::warn!("could not close the session of a database change: {error}");
        }
        ran
    }

    /// The server's users (PostgreSQL roles).
    pub async fn users(&self, session_id: &str) -> Result<Vec<ServerUser>, AdminError> {
        let dialect = self.dialect(session_id)?;
        let reserved = self.pool.exclusive(session_id).await?;
        let rows = query_rows(&*reserved.session, dialect.users_sql(), &[]).await?;
        Ok(rows.iter().filter_map(reads::user).collect())
    }

    /// What `user` was granted, by scope.
    pub async fn user_grants(
        &self,
        session_id: &str,
        user: &UserRef,
    ) -> Result<Vec<UserGrant>, AdminError> {
        let dialect = self.dialect(session_id)?;
        let reserved = self.pool.exclusive(session_id).await?;
        let params = dialect.grantee_params(user);
        let mut rows: Vec<Row> = Vec::new();
        for sql in dialect.grants_sql() {
            rows.extend(query_rows(&*reserved.session, sql, &params).await?);
        }
        Ok(reads::grants(&rows))
    }

    /// The statements `apply_user_change` would run, with the password hidden.
    pub async fn preview_user_change(
        &self,
        session_id: &str,
        change: &UserChange,
    ) -> Result<Vec<String>, AdminError> {
        let dialect = self.dialect(session_id)?;
        let readable = self.readable_schemas(session_id, change).await?;
        Ok(user_script(dialect, change, Password::Hidden, &readable)?.statements)
    }

    /// Creates a user, sets its password, or grants or revokes privileges. A change of several statements
    /// leaves nothing behind when one fails.
    pub async fn apply_user_change(
        &self,
        session_id: &str,
        change: &UserChange,
    ) -> Result<(), AdminError> {
        let dialect = self.dialect(session_id)?;
        self.refuse_if_read_only(session_id)?;
        let readable = self.readable_schemas(session_id, change).await?;
        let script = user_script(dialect, change, Password::Shown, &readable)?;
        let reserved = self.pool.exclusive(session_id).await?;
        Ok(run_script(&*reserved.session, &script).await?)
    }

    /// For a new read-only user, the current database and the schemas the session's login sees; nothing
    /// otherwise.
    async fn readable_schemas(
        &self,
        session_id: &str,
        change: &UserChange,
    ) -> Result<ReadableSchemas, AdminError> {
        if !matches!(
            change,
            UserChange::Create {
                read_only: true,
                ..
            }
        ) {
            return Ok(ReadableSchemas::default());
        }
        let database = self
            .catalog
            .list_databases(session_id)
            .await?
            .into_iter()
            .find(|database| database.is_current)
            .map(|database| database.name)
            .unwrap_or_default();
        let tree = self.catalog.schema(session_id).await?;
        Ok(ReadableSchemas {
            database,
            schemas: tree.schemas.into_iter().map(|schema| schema.name).collect(),
        })
    }

    /// `name` exists, is not the database the session is in, and is not one of the server's own.
    async fn check_droppable(&self, session_id: &str, name: &str) -> Result<(), AdminError> {
        let databases = self.catalog.list_databases(session_id).await?;
        let Some(database) = databases.iter().find(|database| database.name == name) else {
            return Ok(());
        };
        if database.is_current {
            return Err(AdminRefusal::CurrentDatabase.into());
        }
        if database.is_system {
            return Err(AdminRefusal::SystemDatabase.into());
        }
        Ok(())
    }

    /// The dialect and the reserved session for a change that stops another session.
    async fn for_change(
        &self,
        session_id: &str,
    ) -> Result<(&'static dyn AdminDialect, ExclusiveSession), AdminError> {
        let dialect = self.dialect(session_id)?;
        self.refuse_if_read_only(session_id)?;
        Ok((dialect, self.pool.exclusive(session_id).await?))
    }

    fn dialect(&self, session_id: &str) -> Result<&'static dyn AdminDialect, AdminError> {
        let engine = self.pool.engine(session_id)?;
        engine_dialect(engine)
            .admin
            .ok_or(AdminError::Refused(AdminRefusal::NoServer))
    }

    fn refuse_if_read_only(&self, session_id: &str) -> Result<(), AdminError> {
        if self.pool.is_read_only(session_id)? {
            return Err(AdminError::ReadOnly);
        }
        Ok(())
    }
}
