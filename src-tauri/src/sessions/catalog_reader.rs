//! Reading what a session's server holds: its databases, schemas, tables and objects.

use std::sync::Arc;

use crate::domain::{
    ColumnMeta, DatabaseInfo, LoginPrivileges, SchemaDiagram, SchemaObjectRef, SchemaObjects,
    SchemaTree, TableStructure,
};
use crate::drivers::{
    DatabaseCatalog, LoginInspector, RowEstimator, SchemaIntrospector, SchemaObjectReader,
    TableStructureReader,
};

use super::error::SessionError;
use super::pool::SessionPool;

/// Catalog reads on the pool's sessions. They do not wait for a running statement, and run again on a new
/// connection when theirs is lost, since they only read.
pub struct CatalogReader {
    pool: Arc<SessionPool>,
}

impl CatalogReader {
    pub(super) fn new(pool: Arc<SessionPool>) -> Self {
        Self { pool }
    }

    /// The databases of the server `session_id` is connected to.
    pub async fn list_databases(
        &self,
        session_id: &str,
    ) -> Result<Vec<DatabaseInfo>, SessionError> {
        self.pool
            .read(session_id, &(), |session, ()| session.list_databases())
            .await
    }

    /// What the user `session_id` logged in as may do; `None` for an engine without logins.
    pub async fn login_privileges(
        &self,
        session_id: &str,
    ) -> Result<Option<LoginPrivileges>, SessionError> {
        self.pool
            .read(session_id, &(), |session, ()| session.login_privileges())
            .await
    }

    /// The engine's estimate of a table's rows, from its statistics; `None` when it has none. Only Explain
    /// asks for it, to tell the large tables a plan reads in full.
    pub async fn estimate_table_rows(
        &self,
        session_id: &str,
        schema: &str,
        table: &str,
    ) -> Result<Option<u64>, SessionError> {
        self.pool
            .read(session_id, &(schema, table), |session, (schema, table)| {
                session.estimated_row_count(schema, table)
            })
            .await
    }

    pub async fn schema(&self, session_id: &str) -> Result<SchemaTree, SessionError> {
        self.pool
            .read(session_id, &(), |session, ()| session.schema())
            .await
    }

    pub async fn columns(
        &self,
        session_id: &str,
        schema: &str,
        table: &str,
    ) -> Result<Vec<ColumnMeta>, SessionError> {
        self.pool
            .read(session_id, &(schema, table), |session, (schema, table)| {
                session.columns(schema, table)
            })
            .await
    }

    /// The full structure of one table or view, for the Structure tab.
    pub async fn table_structure(
        &self,
        session_id: &str,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, SessionError> {
        self.pool
            .read(session_id, &(schema, table), |session, (schema, table)| {
                session.table_structure(schema, table)
            })
            .await
    }

    /// Every table and view of `schema` with columns, keys and indexes, and their foreign keys, for the
    /// diagram.
    pub async fn schema_diagram(
        &self,
        session_id: &str,
        schema: &str,
    ) -> Result<SchemaDiagram, SessionError> {
        self.pool
            .read(session_id, &schema, |session, schema| {
                session.schema_diagram(schema)
            })
            .await
    }

    /// The routines, sequences, enum types and events of one schema, for the sidebar.
    pub async fn schema_objects(
        &self,
        session_id: &str,
        schema: &str,
    ) -> Result<SchemaObjects, SessionError> {
        self.pool
            .read(session_id, schema, |session, schema| {
                session.schema_objects(schema)
            })
            .await
    }

    /// The SQL that recreates one routine, sequence, enum type or event, for the DDL viewer.
    pub async fn object_definition(
        &self,
        session_id: &str,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, SessionError> {
        self.pool
            .read(
                session_id,
                &(schema, object),
                |session, (schema, object)| session.object_definition(schema, object),
            )
            .await
    }
}
