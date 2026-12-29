//! Changes SQLite's `ALTER TABLE` cannot make: the table is recreated with the new definition and its rows
//! copied over, following the procedure in SQLite's documentation (https://sqlite.org/lang_altertable.html).
//!
//! Foreign keys go off first, or dropping the old table would cascade to the rows that reference it; that
//! pragma does nothing inside a transaction, so it brackets the `BEGIN`. Since nothing checks them meanwhile,
//! `foreign_key_check` runs before the `COMMIT`.

use std::sync::Mutex;

use crate::dialects::engine_dialect;
use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};
use crate::sql::named_words;

use super::builder::build_schema_changes;
use super::create_table::{CreateTable, CreateTableError};
use super::dialect::referential_action;
use super::service::ApplySchemaChangesError;
use super::types::SchemaChange;

const TEMPORARY_SUFFIX: &str = "__oxbow_rebuild";

/// Applies `changes` in one transaction, recreating a table for each change that needs it.
pub(super) async fn apply_with_rebuilds(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    changes: &[SchemaChange],
) -> Result<(), ApplySchemaChangesError> {
    // Each change is built alone, so a failure names it, and all of them first, so an invalid one touches nothing.
    let mut built = Vec::with_capacity(changes.len());
    for (index, change) in changes.iter().enumerate() {
        let statements = build_schema_changes(engine, schema, std::slice::from_ref(change))
            .map_err(|mut invalid| {
                invalid.index = index;
                invalid
            })?;
        built.push(statements);
    }
    let transaction = |source| ApplySchemaChangesError::Transaction { source };
    let foreign_keys_on = read(session, "PRAGMA foreign_keys")
        .await
        .map_err(transaction)?
        .first()
        .is_some_and(|row| row.first() == Some(&Cell::Int(1)));
    let violations_before = violations(session).await.map_err(transaction)?;
    run(session, "PRAGMA foreign_keys = OFF")
        .await
        .map_err(transaction)?;
    let result = in_transaction(session, engine, schema, changes, &built, violations_before).await;
    if foreign_keys_on && let Err(error) = run(session, "PRAGMA foreign_keys = ON").await {
        log::error!("turning foreign keys back on failed: {error}");
    }
    result
}

async fn in_transaction(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    changes: &[SchemaChange],
    built: &[Vec<super::builder::DdlStatement>],
    violations_before: usize,
) -> Result<(), ApplySchemaChangesError> {
    run(session, "BEGIN")
        .await
        .map_err(|source| ApplySchemaChangesError::Transaction { source })?;
    for (index, (change, statements)) in changes.iter().zip(built).enumerate() {
        let dialect = engine_dialect(engine).ddl;
        let applied = if statements.is_empty() {
            Ok(())
        } else if dialect.rebuilds_table(change) {
            rebuild(session, engine, schema, change).await
        } else {
            run_all(session, statements).await
        };
        if let Err(source) = applied {
            rollback(session).await;
            return Err(ApplySchemaChangesError::ChangeFailed {
                index,
                last: index,
                applied: 0,
                source,
            });
        }
    }
    let checked = violations(session).await;
    let last = changes.len().saturating_sub(1);
    match checked {
        Ok(after) if after > violations_before => {
            rollback(session).await;
            return Err(ApplySchemaChangesError::ChangeFailed {
                index: last,
                last,
                applied: 0,
                source: query_error(format!(
                    "the changes leave {} rows that break a foreign key",
                    after - violations_before
                )),
            });
        }
        Ok(_) => {}
        Err(source) => {
            rollback(session).await;
            return Err(ApplySchemaChangesError::Transaction { source });
        }
    }
    if let Err(source) = run(session, "COMMIT").await {
        rollback(session).await;
        return Err(ApplySchemaChangesError::Transaction { source });
    }
    Ok(())
}

async fn run_all(
    session: &dyn Session,
    statements: &[super::builder::DdlStatement],
) -> Result<(), DriverError> {
    for statement in statements {
        run(session, &statement.sql).await?;
    }
    Ok(())
}

/// The table recreated with `change` applied to its `CREATE TABLE`. Its indexes and triggers go with the old
/// table, so they are created again from their own statements.
async fn rebuild(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    change: &SchemaChange,
) -> Result<(), DriverError> {
    let dialect = engine_dialect(engine).ddl;
    let table = changed_table(change);
    let quoted_schema = dialect.quote(schema);
    let catalog = format!("{quoted_schema}.sqlite_schema");
    let table_literal = dialect.string_literal(table);
    let definition = read(
        session,
        &format!("SELECT sql FROM {catalog} WHERE type = 'table' AND name = {table_literal}"),
    )
    .await?;
    let Some(Some(Cell::Text(create))) = definition.first().map(|row| row.first()) else {
        return Err(query_error(format!("no such table: {table}")));
    };
    let mut parsed = CreateTable::parse(create).map_err(refused)?;
    match change {
        SchemaChange::AlterColumn { after, .. } => parsed.alter_column(after).map_err(refused)?,
        SchemaChange::AddForeignKey {
            columns,
            name,
            referenced_table,
            referenced_columns,
            on_update,
            on_delete,
            ..
        } => {
            let list = |names: &[String]| {
                names
                    .iter()
                    .map(|name| dialect.quote(name))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let constraint = name
                .as_deref()
                .map(|name| format!("CONSTRAINT {} ", dialect.quote(name)))
                .unwrap_or_default();
            // `REFERENCES` takes a bare table: the target is always in the same database.
            parsed.add_constraint(format!(
                "{constraint}FOREIGN KEY ({}) REFERENCES {} ({}) ON UPDATE {} ON DELETE {}",
                list(columns),
                dialect.quote(referenced_table),
                list(referenced_columns),
                referential_action(*on_update),
                referential_action(*on_delete),
            ));
        }
        SchemaChange::DropForeignKey { name, .. } => {
            let columns = match parsed.foreign_key_columns(name) {
                Some(columns) => columns,
                None => foreign_key_columns(session, engine, schema, table, name).await?,
            };
            parsed.drop_foreign_key(&columns).map_err(refused)?;
        }
        SchemaChange::DropColumn { column, .. } => {
            refuse_if_used(session, engine, &catalog, table, column).await?;
            parsed.drop_column(column).map_err(refused)?;
        }
        other => return Err(query_error(format!("{other:?} does not recreate a table"))),
    }

    let dropped_column = match change {
        SchemaChange::DropColumn { column, .. } => Some(column.as_str()),
        _ => None,
    };
    let dependents = read(
        session,
        &format!(
            "SELECT sql FROM {catalog} WHERE type IN ('index', 'trigger') \
             AND tbl_name = {table_literal} AND sql IS NOT NULL"
        ),
    )
    .await?;
    // An index over a dropped column goes with it, as in PostgreSQL. Triggers were refused above.
    let dependents: Vec<Row> = dependents
        .into_iter()
        .filter(|row| match (dropped_column, row.first()) {
            (Some(column), Some(Cell::Text(sql))) => !index_uses(engine, sql, column),
            _ => true,
        })
        .collect();
    let sequence = autoincrement_value(session, &catalog, &quoted_schema, &table_literal).await?;
    // Generated columns cannot be written, and hidden ones are not stored as columns of the copy.
    let columns: Vec<String> = read(
        session,
        &format!(
            "SELECT name FROM pragma_table_xinfo({table_literal}, {}) WHERE hidden = 0",
            dialect.string_literal(schema)
        ),
    )
    .await?
    .into_iter()
    .filter_map(|row| match row.into_iter().next() {
        Some(Cell::Text(name)) if dropped_column != Some(name.as_str()) => {
            Some(dialect.quote(&name))
        }
        _ => None,
    })
    .collect();
    let columns = columns.join(", ");
    let bare_temporary = dialect.quote(&format!("{table}{TEMPORARY_SUFFIX}"));
    let temporary = format!("{quoted_schema}.{bare_temporary}");
    let old = format!("{quoted_schema}.{}", dialect.quote(table));

    run(session, &parsed.to_sql(&temporary)).await?;
    run(
        session,
        &format!("INSERT INTO {temporary} ({columns}) SELECT {columns} FROM {old}"),
    )
    .await?;
    run(session, &format!("DROP TABLE {old}")).await?;
    // The legacy mode leaves what refers to the table by name as it is, which is what the procedure needs:
    // those references must keep naming the original table, not follow the temporary one.
    run(session, "PRAGMA legacy_alter_table = ON").await?;
    let renamed = run(
        session,
        &format!("ALTER TABLE {temporary} RENAME TO {}", dialect.quote(table)),
    )
    .await;
    run(session, "PRAGMA legacy_alter_table = OFF").await?;
    renamed?;
    // The copy only numbers up to its highest row; a deleted row's id must still not come back.
    if let Some(value) = sequence {
        let sequences = format!("{quoted_schema}.sqlite_sequence");
        run(
            session,
            &format!("DELETE FROM {sequences} WHERE name = {table_literal}"),
        )
        .await?;
        run(
            session,
            &format!("INSERT INTO {sequences} (name, seq) VALUES ({table_literal}, {value})"),
        )
        .await?;
    }
    for row in dependents {
        if let Some(Cell::Text(sql)) = row.first() {
            run(session, sql).await?;
        }
    }
    Ok(())
}

/// The `AUTOINCREMENT` counter of the table, when it has one.
async fn autoincrement_value(
    session: &dyn Session,
    catalog: &str,
    quoted_schema: &str,
    table_literal: &str,
) -> Result<Option<i64>, DriverError> {
    let exists = read(
        session,
        &format!("SELECT 1 FROM {catalog} WHERE name = 'sqlite_sequence'"),
    )
    .await?;
    if exists.is_empty() {
        return Ok(None);
    }
    let rows = read(
        session,
        &format!("SELECT seq FROM {quoted_schema}.sqlite_sequence WHERE name = {table_literal}"),
    )
    .await?;
    Ok(rows.first().and_then(|row| match row.first() {
        Some(Cell::Int(value)) => Some(*value),
        _ => None,
    }))
}

/// Whether the part of a `CREATE INDEX` after `ON` names `column`; a trigger's text never counts here.
fn index_uses(engine: EngineKind, sql: &str, column: &str) -> bool {
    let words = named_words(engine, sql);
    let Some(first) = words.first() else {
        return false;
    };
    if !first.eq_ignore_ascii_case("create")
        || words
            .iter()
            .any(|word| word.eq_ignore_ascii_case("trigger"))
    {
        return false;
    }
    words
        .iter()
        .skip_while(|word| !word.eq_ignore_ascii_case("on"))
        .skip(2)
        .any(|word| word.eq_ignore_ascii_case(column))
}

/// A trigger on the table or a view over it that names the column would break, so the change is refused and
/// says which, as SQLite's own `DROP COLUMN` and PostgreSQL do. By words, so it can refuse more than it must.
async fn refuse_if_used(
    session: &dyn Session,
    engine: EngineKind,
    catalog: &str,
    table: &str,
    column: &str,
) -> Result<(), DriverError> {
    let rows = read(
        session,
        &format!(
            "SELECT type, name, sql FROM {catalog} WHERE type IN ('trigger', 'view') AND sql IS NOT NULL"
        ),
    )
    .await?;
    for row in rows {
        let [Cell::Text(kind), Cell::Text(name), Cell::Text(sql)] = row.as_slice() else {
            continue;
        };
        let words = named_words(engine, sql);
        let names = |wanted: &str| words.iter().any(|word| word.eq_ignore_ascii_case(wanted));
        if names(table) && names(column) {
            return Err(query_error(format!(
                "{kind} \"{name}\" uses column \"{column}\": change or drop it first"
            )));
        }
    }
    Ok(())
}

fn changed_table(change: &SchemaChange) -> &str {
    match change {
        SchemaChange::AlterColumn { table, .. }
        | SchemaChange::AddForeignKey { table, .. }
        | SchemaChange::DropForeignKey { table, .. }
        | SchemaChange::CreateTable { table, .. }
        | SchemaChange::RenameTable { table, .. }
        | SchemaChange::DropTable { table }
        | SchemaChange::SetTableComment { table, .. }
        | SchemaChange::AddColumn { table, .. }
        | SchemaChange::RenameColumn { table, .. }
        | SchemaChange::DropColumn { table, .. }
        | SchemaChange::CreateIndex { table, .. }
        | SchemaChange::DropIndex { table, .. } => table,
    }
}

/// The columns of the foreign key shown as `name`. SQLite keeps no constraint names, so the driver names each
/// one from its table and columns; this looks up the key with that name.
async fn foreign_key_columns(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    table: &str,
    name: &str,
) -> Result<Vec<String>, DriverError> {
    let dialect = engine_dialect(engine).ddl;
    let rows = read(
        session,
        &format!(
            "SELECT id, \"from\" FROM pragma_foreign_key_list({}, {}) ORDER BY id, seq",
            dialect.string_literal(table),
            dialect.string_literal(schema)
        ),
    )
    .await?;
    let mut groups: Vec<(Cell, Vec<String>)> = Vec::new();
    for row in rows {
        let [id, Cell::Text(column)] = <[Cell; 2]>::try_from(row)
            .map_err(|_| query_error("the foreign key list could not be read".to_owned()))?
        else {
            continue;
        };
        match groups.last_mut() {
            Some((last, columns)) if *last == id => columns.push(column),
            _ => groups.push((id, vec![column])),
        }
    }
    groups
        .into_iter()
        .map(|(_, columns)| columns)
        .find(|columns| format!("{table}_{}_fkey", columns.join("_")) == name)
        .ok_or_else(|| query_error(format!("no foreign key named {name}")))
}

async fn violations(session: &dyn Session) -> Result<usize, DriverError> {
    Ok(read(session, "PRAGMA foreign_key_check").await?.len())
}

fn refused(error: CreateTableError) -> DriverError {
    query_error(error.to_string())
}

fn query_error(message: String) -> DriverError {
    DriverError::Query {
        message,
        code: None,
    }
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    read(session, sql).await.map(|_| ())
}

/// The original error is what the user needs to see, so a failed rollback is only logged.
async fn rollback(session: &dyn Session) {
    if let Err(error) = run(session, "ROLLBACK").await {
        log::error!("ROLLBACK after a failed schema change failed: {error}");
    }
}

async fn read(session: &dyn Session, sql: &str) -> Result<Vec<Row>, DriverError> {
    let sink = KeepRows::default();
    session.execute(sql, &[], &sink).await?;
    Ok(sink.rows.into_inner().unwrap_or_default())
}

#[derive(Default)]
struct KeepRows {
    rows: Mutex<Vec<Row>>,
}

impl BatchSink for KeepRows {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(rows);
        Ok(SinkFlow::Continue)
    }
}
