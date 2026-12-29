//! The tools that only read: the shared connections, their tables and structure, queries and plans.

use serde_json::{Value, json};

use crate::domain::{ConnectionConfig, SchemaTree, TableStructure};
use crate::mcp::access::{ChangesAccess, QueryAccess};
use crate::mcp::format::{format_plan, format_rows, format_tables};
use crate::mcp::hidden_query::{StatementUse, filter_result};
use crate::mcp::read_query::{ReadOutput, run_read_only};
use crate::sessions::SessionError;
use crate::sql::explain_statement;

use super::McpService;
use super::arguments::{optional_str, required_str};
use super::outcome::{CallLog, Refusal};
use super::permissions::{Needs, WHERE_TO_SHARE, ensure_not_hidden, ensure_read};

/// Rows `run_query` returns when the agent does not ask for a number, and the most it may ask for.
pub(super) const DEFAULT_ROWS: usize = 100;

pub(super) const MAX_ROWS: usize = 1_000;

/// The one schema of `tree` that has a table or view called `table`.
pub(super) fn schema_of(tree: &SchemaTree, table: &str) -> Result<String, Refusal> {
    let mut found = tree
        .schemas
        .iter()
        .filter(|schema| schema.tables.iter().any(|node| node.name == table))
        .map(|schema| schema.name.clone());
    match (found.next(), found.next()) {
        (Some(schema), None) => Ok(schema),
        (None, _) => Err(no_such_table(table)),
        (Some(_), Some(_)) => Err(Refusal::blocked(format!(
            "`{table}` exists in several schemas; pass `schema`."
        ))),
    }
}

pub(super) fn no_such_table(table: &str) -> Refusal {
    Refusal::blocked(format!(
        "No table or view `{table}`. Call list_tables for the names."
    ))
}

impl McpService {
    pub(super) fn list_connections(&self) -> Result<String, Refusal> {
        let settings = self.access.settings();
        let connections: Vec<Value> = self
            .saved_connections()?
            .iter()
            .filter_map(|config| {
                let access = settings.access(&config.id);
                access.is_shared().then(|| {
                    json!({
                        "id": config.id,
                        "name": config.name,
                        "engine": config.engine,
                        "database": config.database,
                        "schema": access.schema,
                        "queries": match access.queries {
                            QueryAccess::Off => "off",
                            QueryAccess::ReadOnly => "readOnly",
                            QueryAccess::ReadWrite => "readWrite",
                        },
                        "changes": match access.changes {
                            ChangesAccess::Off => "off",
                            ChangesAccess::ReviewInOxbow => "reviewInOxbow",
                        },
                        "editor": access.editor,
                        "protected": settings.is_protected(&config.id),
                        "openInOxbow": self.pool.is_open_in_window(&config.id),
                    })
                })
            })
            .collect();
        if connections.is_empty() {
            return Ok(format!(
                "No connection is shared with agents. Ask the user to share one in Oxbow ({WHERE_TO_SHARE})."
            ));
        }
        Ok(serde_json::to_string_pretty(&connections).unwrap_or_default())
    }

    pub(super) async fn list_tables(
        &self,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Schema)?;
        let schema_filter = optional_str(arguments, "schema");
        let tree = self
            .with_session(&config.id, |session_id| async move {
                self.catalog.schema(&session_id).await
            })
            .await?;
        let tree = self.hidden(&config.id).tree(tree);
        let tree = match schema_filter {
            Some(name) => SchemaTree {
                schemas: tree
                    .schemas
                    .into_iter()
                    .filter(|schema| schema.name == name)
                    .collect(),
            },
            None => tree,
        };
        Ok(format_tables(&tree))
    }

    pub(super) async fn describe_table(
        &self,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Schema)?;
        let structure = self.table_structure(&config, arguments).await?;
        Ok(serde_json::to_string_pretty(&structure).unwrap_or_default())
    }

    /// The structure of the table the `table` (and optional `schema`) arguments name on `config`.
    pub(super) async fn table_structure(
        &self,
        config: &ConnectionConfig,
        arguments: &Value,
    ) -> Result<TableStructure, Refusal> {
        let structure = self.unfiltered_structure(config, arguments).await?;
        // Hidden columns are gone, and so is a primary key that has one: a proposal can neither set nor
        // key on them, and is refused as if they did not exist.
        Ok(self.hidden(&config.id).structure(config.engine, structure))
    }

    /// `table_structure` with the hidden columns still in; a hidden table is refused all the same.
    pub(super) async fn unfiltered_structure(
        &self,
        config: &ConnectionConfig,
        arguments: &Value,
    ) -> Result<TableStructure, Refusal> {
        let table = required_str(arguments, "table")?.to_owned();
        let hidden = self.hidden(&config.id);
        let schema = match optional_str(arguments, "schema") {
            Some(schema) => schema.to_owned(),
            None => {
                let tree = self
                    .with_session(&config.id, |session_id| async move {
                        self.catalog.schema(&session_id).await
                    })
                    .await?;
                schema_of(&hidden.tree(tree), &table)?
            }
        };
        // As if it did not exist: the same answer `schema_of` gives for a missing table.
        if hidden.hides_table(&schema, &table) {
            return Err(no_such_table(&table));
        }
        self.with_session(&config.id, |session_id| {
            let (schema, table) = (schema.clone(), table.clone());
            async move {
                self.catalog
                    .table_structure(&session_id, &schema, &table)
                    .await
            }
        })
        .await
    }

    pub(super) async fn run_query(
        &self,
        request_key: &str,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Reads)?;
        let sql = required_str(arguments, "sql")?.to_owned();
        log.sql = Some(sql.clone());
        let limit = arguments
            .get("limit")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_ROWS, |limit| {
                usize::try_from(limit)
                    .unwrap_or(MAX_ROWS)
                    .clamp(1, MAX_ROWS)
            });
        ensure_read(config.engine, &sql)?;
        let hidden = self.hidden(&config.id);
        ensure_not_hidden(&hidden, config.engine, &sql, StatementUse::Read)?;
        let output = self
            .read_only(request_key, &config.id, sql.clone(), limit)
            .await?;
        let output = filter_result(&hidden, config.engine, &sql, output)
            .map_err(|reason| Refusal::blocked(format!("Blocked: {reason}.")))?;
        log.rows = Some(output.rows.len() as u64);
        Ok(format_rows(&output, limit))
    }

    /// The plan of one read statement. Oxbow writes the `EXPLAIN` itself (never `ANALYZE`, which would run the
    /// query); the agent's own `EXPLAIN` is refused.
    pub(super) async fn explain_query(
        &self,
        request_key: &str,
        arguments: &Value,
        log: &mut CallLog,
    ) -> Result<String, Refusal> {
        let config = self.shared_connection(arguments, log, Needs::Reads)?;
        let sql = required_str(arguments, "sql")?.to_owned();
        log.sql = Some(sql.clone());
        ensure_read(config.engine, &sql)?;
        // A plan names the tables and columns it reads.
        ensure_not_hidden(
            &self.hidden(&config.id),
            config.engine,
            &sql,
            StatementUse::Read,
        )?;
        let plan_sql = explain_statement(config.engine, &sql)
            .map_err(|refusal| Refusal::blocked(format!("Blocked: {refusal}.")))?;
        let output = self.read_only(request_key, &config.id, plan_sql, 1).await?;
        log.rows = Some(output.rows.len() as u64);
        Ok(format_plan(&output))
    }

    /// Runs `sql`, already classified as a read, in the MCP session of `connection_id`.
    pub(super) async fn read_only(
        &self,
        request_key: &str,
        connection_id: &str,
        sql: String,
        limit: usize,
    ) -> Result<ReadOutput, Refusal> {
        let read = self.with_session(connection_id, |session_id| {
            let sql = sql.clone();
            let timeout = self.query_timeout;
            async move {
                let exclusive = self.pool.exclusive(&session_id).await?;
                run_read_only(&*exclusive.session, &sql, limit, timeout)
                    .await
                    .map_err(SessionError::from)
            }
        });
        self.cancellable(request_key, connection_id, read).await
    }
}
