//! `BackupSource` and `RestoreTarget` for PostgreSQL.
//!
//! A backup reads everything inside one `REPEATABLE READ` read-only transaction, so the catalog and every
//! table come from the same snapshot. The file follows `pg_dump`'s order: what tables need (schemas,
//! extensions, types, sequences, functions), the tables bare, the rows, and only then keys, views, indexes,
//! foreign keys and triggers, so rows go in without index upkeep and no statement names something that is
//! not there yet. A restore is one transaction: PostgreSQL rolls schema changes back with it.

mod order;
mod sql;

use async_trait::async_trait;
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::domain::{
    BackupPlan, BackupScope, BackupStatement, BackupTable, DriverError, NotExported,
};
use crate::drivers::{BackupSource, RestoreTarget};

use super::errors::{self, Phase};
use super::session::PostgresSession;

/// The snapshot, and the settings the plan and the rows are read under: an empty `search_path` makes the
/// server qualify every name it prints, and the rest pins how values are written as text (ISO dates, UTC,
/// hex `bytea`, floats with every digit) whatever the server or the role defaults to.
const BEGIN_BACKUP: &str = "
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY;
SET LOCAL search_path TO '';
SET LOCAL statement_timeout = 0;
SET LOCAL DateStyle = 'ISO, MDY';
SET LOCAL IntervalStyle = 'postgres';
SET LOCAL TimeZone = 'UTC';
SET LOCAL bytea_output = 'hex';
SET LOCAL extra_float_digits = 3;
";

/// What the file sets before anything else, as `pg_dump` does: no timeouts, UTF-8, standard strings, function
/// bodies taken as written (they may name objects created later), and the empty `search_path` the
/// statements were written under.
const PREAMBLE: [&str; 7] = [
    "SET statement_timeout = 0",
    "SET lock_timeout = 0",
    "SET client_encoding = 'UTF8'",
    "SET standard_conforming_strings = on",
    "SET check_function_bodies = false",
    "SET client_min_messages = warning",
    "SELECT pg_catalog.set_config('search_path', '', false)",
];

#[async_trait]
impl BackupSource for PostgresSession {
    async fn begin_backup(&self) -> Result<(), DriverError> {
        self.client
            .batch_execute(BEGIN_BACKUP)
            .await
            .map_err(to_driver_error)
    }

    async fn backup_plan(&self, scope: &BackupScope) -> Result<BackupPlan, DriverError> {
        let schema = scope.schema.as_deref();
        let server = self
            .client
            .query_one(sql::SERVER_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        let (server, database): (String, String) = (text(&server, 0)?, text(&server, 1)?);

        let mut before_data = Vec::new();
        before_data.extend(plain(self.statements(sql::SCHEMAS_SQL, schema).await?));
        before_data.extend(plain(self.extensions().await?));
        before_data.extend(plain(self.statements(sql::TYPES_SQL, schema).await?));
        before_data.extend(plain(self.statements(sql::SEQUENCES_SQL, schema).await?));
        let (early_routines, late_routines) = self.routines(schema).await?;
        before_data.extend(plain(early_routines));
        before_data.extend(plain(self.statements(sql::TABLES_SQL, schema).await?));

        let (views, refreshes) = self.views(schema).await?;
        let mut after_data = Vec::new();
        for query in [
            sql::SEQUENCE_VALUES_SQL,
            sql::SEQUENCE_OWNERS_SQL,
            sql::KEYS_SQL,
        ] {
            after_data.extend(plain(self.statements(query, schema).await?));
        }
        after_data.extend(plain(late_routines));
        after_data.extend(plain(views));
        for query in [
            sql::INDEXES_SQL,
            sql::FOREIGN_KEYS_SQL,
            sql::TRIGGERS_SQL,
            sql::RULES_SQL,
            sql::COMMENTS_SQL,
        ] {
            after_data.extend(plain(self.statements(query, schema).await?));
        }
        after_data.extend(plain(refreshes));

        Ok(BackupPlan {
            server,
            database,
            preamble: PREAMBLE.iter().map(|line| (*line).to_owned()).collect(),
            before_data,
            tables: self.tables(schema).await?,
            after_data,
            closing: Vec::new(),
            not_exported: self.not_exported(schema).await?,
        })
    }

    async fn end_backup(&self) -> Result<(), DriverError> {
        self.client
            .batch_execute("ROLLBACK")
            .await
            .map_err(to_driver_error)
    }
}

impl PostgresSession {
    async fn scoped_rows(
        &self,
        query: &str,
        schema: Option<&str>,
    ) -> Result<Vec<Row>, DriverError> {
        let params: [&(dyn ToSql + Sync); 1] = [&schema];
        self.client
            .query(&sql::scoped(query), &params)
            .await
            .map_err(to_driver_error)
    }

    /// The first column of every row of a query that returns one statement per row.
    async fn statements(
        &self,
        query: &str,
        schema: Option<&str>,
    ) -> Result<Vec<String>, DriverError> {
        self.scoped_rows(query, schema)
            .await?
            .iter()
            .map(|row| text(row, 0))
            .collect()
    }

    /// Each extension after the schema it lives in.
    async fn extensions(&self) -> Result<Vec<String>, DriverError> {
        let rows = self
            .client
            .query(sql::EXTENSIONS_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        let mut statements = Vec::new();
        for row in &rows {
            let schema: Option<String> = row.try_get(0).map_err(to_driver_error)?;
            statements.extend(schema);
            statements.push(text(row, 1)?);
        }
        Ok(statements)
    }

    /// The routines that can be created before the tables, and the ones that need them.
    async fn routines(
        &self,
        schema: Option<&str>,
    ) -> Result<(Vec<String>, Vec<String>), DriverError> {
        let mut early = Vec::new();
        let mut late = Vec::new();
        for row in &self.scoped_rows(sql::ROUTINES_SQL, schema).await? {
            let definition = text(row, 0)?.trim_end().to_owned();
            let needs_tables: bool = row.try_get(1).map_err(to_driver_error)?;
            if needs_tables {
                late.push(definition);
            } else {
                early.push(definition);
            }
        }
        Ok((early, late))
    }

    /// The views, each after the views it reads, and the `REFRESH` of each materialized view in the same
    /// order.
    async fn views(&self, schema: Option<&str>) -> Result<(Vec<String>, Vec<String>), DriverError> {
        let rows = self.scoped_rows(sql::VIEWS_SQL, schema).await?;
        let reads = self
            .client
            .query(sql::VIEW_DEPENDENCIES_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        let reads = reads
            .iter()
            .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
            .collect::<Result<Vec<(u32, u32)>, tokio_postgres::Error>>()
            .map_err(to_driver_error)?;
        let views = rows
            .iter()
            .map(|row| {
                let refresh: Option<String> = row.try_get(2)?;
                Ok((row.try_get(0)?, (row.try_get::<_, String>(1)?, refresh)))
            })
            .collect::<Result<Vec<(u32, _)>, tokio_postgres::Error>>()
            .map_err(to_driver_error)?;
        Ok(order::after_dependencies(views, &reads).into_iter().fold(
            (Vec::new(), Vec::new()),
            |(mut creates, mut refreshes), (create, refresh)| {
                creates.push(create);
                refreshes.extend(refresh);
                (creates, refreshes)
            },
        ))
    }

    async fn tables(&self, schema: Option<&str>) -> Result<Vec<BackupTable>, DriverError> {
        let rows = self.scoped_rows(sql::TABLE_ROWS_SQL, schema).await?;
        let mut tables = Vec::with_capacity(rows.len());
        for row in &rows {
            // A table without a column to insert has no rows worth writing.
            let select: Option<String> = row.try_get(1).map_err(to_driver_error)?;
            let Some(select) = select else {
                continue;
            };
            tables.push(BackupTable {
                name: text(row, 0)?,
                select,
                insert: text(row, 2)?,
            });
        }
        Ok(tables)
    }

    async fn not_exported(&self, schema: Option<&str>) -> Result<Vec<NotExported>, DriverError> {
        let mut skipped = self
            .scoped_rows(sql::NOT_EXPORTED_SQL, schema)
            .await?
            .iter()
            .map(|row| {
                Ok(NotExported {
                    kind: text(row, 0)?,
                    name: text(row, 1)?,
                    reason: text(row, 2)?,
                })
            })
            .collect::<Result<Vec<_>, DriverError>>()?;
        skipped.push(NotExported::new(
            "privileges",
            "owners and grants",
            "every object belongs to the user who restores it",
        ));
        Ok(skipped)
    }
}

#[async_trait]
impl RestoreTarget for PostgresSession {
    async fn create_database(&self, name: &str) -> Result<(), DriverError> {
        self.client
            .batch_execute(&format!("CREATE DATABASE {}", quote_identifier(name)))
            .await
            .map_err(to_driver_error)
    }

    async fn relation_count(&self) -> Result<u64, DriverError> {
        let row = self
            .client
            .query_one(sql::RELATION_COUNT_SQL, &[])
            .await
            .map_err(to_driver_error)?;
        let count: i64 = row.try_get(0).map_err(to_driver_error)?;
        Ok(u64::try_from(count).unwrap_or_default())
    }

    fn restores_atomically(&self) -> bool {
        true
    }

    async fn begin_restore(&self) -> Result<(), DriverError> {
        self.client
            .batch_execute("BEGIN")
            .await
            .map_err(to_driver_error)
    }

    async fn finish_restore(&self, keep: bool) -> Result<(), DriverError> {
        let end = if keep { "COMMIT" } else { "ROLLBACK" };
        self.client
            .batch_execute(end)
            .await
            .map_err(to_driver_error)
    }
}

fn plain(statements: Vec<String>) -> impl Iterator<Item = BackupStatement> {
    statements.into_iter().map(BackupStatement::plain)
}

fn text(row: &Row, index: usize) -> Result<String, DriverError> {
    row.try_get(index).map_err(to_driver_error)
}

fn to_driver_error(error: tokio_postgres::Error) -> DriverError {
    errors::map_error(&error, Phase::Session)
}

/// `name` as an identifier: in double quotes, with any double quote inside doubled.
fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_name_is_quoted_whatever_it_holds() {
        assert_eq!(quote_identifier("shop"), "\"shop\"");
        assert_eq!(quote_identifier("odd\"name"), "\"odd\"\"name\"");
    }
}
