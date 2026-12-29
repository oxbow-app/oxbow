use std::collections::BTreeMap;
use std::path::Path;

use async_trait::async_trait;
use rusqlite::{Connection, Row, params};

use crate::ddl::CreateTable;
use crate::domain::{
    CheckConstraint, ColumnIdentity, ColumnMeta, DatabaseInfo, DiagramTable, DriverError,
    ForeignKey, GeneratedColumn, LoginPrivileges, PrimaryKey, ReferentialAction, SchemaDiagram,
    SchemaNode, SchemaObjectKind, SchemaObjectRef, SchemaObjects, SchemaTree, StructureColumn,
    TableIndex, TableKind, TableNode, TableStructure, TableTrigger, TriggerEvent, TriggerTiming,
    UniqueConstraint,
};
use crate::drivers::{
    DatabaseCatalog, LoginInspector, RowEstimator, SchemaIntrospector, SchemaObjectReader,
    TableStructureReader,
};

use super::errors::driver_error;
use super::session::SqliteSession;

/// The name SQLite gives the opened file. Attached databases are not listed.
const MAIN: &str = "main";

/// What the catalog says about a relation.
struct Relation {
    name: String,
    kind: TableKind,
    sql: String,
}

/// A row of `pragma_table_xinfo`.
struct RawColumn {
    name: String,
    data_type: String,
    not_null: bool,
    default: Option<String>,
    key_position: i64,
    hidden: i64,
}

fn query<T>(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, DriverError> {
    let mut statement = connection.prepare(sql).map_err(driver_error)?;
    statement
        .query_map(params, read)
        .map_err(driver_error)?
        .collect::<rusqlite::Result<Vec<T>>>()
        .map_err(driver_error)
}

/// `schema` quoted for use as a qualifier.
fn catalog_of(schema: &str) -> String {
    format!("\"{}\".sqlite_schema", schema.replace('"', "\"\""))
}

fn relations(connection: &Connection, schema: &str) -> Result<Vec<Relation>, DriverError> {
    query(
        connection,
        &format!(
            "SELECT name, type, coalesce(sql, '') FROM {} WHERE type IN ('table', 'view') \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
            catalog_of(schema)
        ),
        [],
        |row| {
            let kind: String = row.get(1)?;
            Ok(Relation {
                name: row.get(0)?,
                kind: if kind == "view" {
                    TableKind::View
                } else {
                    TableKind::Table
                },
                sql: row.get(2)?,
            })
        },
    )
}

fn raw_columns(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<Vec<RawColumn>, DriverError> {
    let columns = query(
        connection,
        "SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?1, ?2)",
        params![table, schema],
        |row| {
            Ok(RawColumn {
                name: row.get(0)?,
                data_type: row.get(1)?,
                not_null: row.get(2)?,
                default: row.get(3)?,
                key_position: row.get(4)?,
                hidden: row.get(5)?,
            })
        },
    )?;
    // 1 is a virtual table's hidden column: not part of the table as the user sees it.
    Ok(columns
        .into_iter()
        .filter(|column| column.hidden != 1)
        .collect())
}

fn primary_key_columns(columns: &[RawColumn]) -> Vec<String> {
    let mut key: Vec<&RawColumn> = columns
        .iter()
        .filter(|column| column.key_position > 0)
        .collect();
    key.sort_by_key(|column| column.key_position);
    key.into_iter().map(|column| column.name.clone()).collect()
}

/// The expression of a generated column, read from the table's `CREATE TABLE`, since no pragma gives it.
fn generated_expression(table_sql: &str, column: &str) -> String {
    let lower = table_sql.to_lowercase();
    let Some(after_name) = lower
        .find(&column.to_lowercase())
        .map(|at| at + column.len())
    else {
        return String::new();
    };
    let Some(open) = lower[after_name..]
        .find("as (")
        .or_else(|| lower[after_name..].find("as("))
        .and_then(|at| {
            table_sql[after_name + at..]
                .find('(')
                .map(|paren| after_name + at + paren)
        })
    else {
        return String::new();
    };
    let mut depth = 0;
    for (offset, character) in table_sql[open..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return table_sql[open + 1..open + offset].trim().to_owned();
        }
    }
    String::new()
}

fn structure_columns(columns: Vec<RawColumn>, table_sql: &str) -> Vec<StructureColumn> {
    let key_size = columns
        .iter()
        .filter(|column| column.key_position > 0)
        .count();
    columns
        .into_iter()
        .map(|column| {
            let is_primary_key = column.key_position > 0;
            // A lone `INTEGER PRIMARY KEY` is the rowid: inserting without it numbers the row.
            let numbers_itself =
                is_primary_key && key_size == 1 && column.data_type.eq_ignore_ascii_case("integer");
            let generated = (column.hidden >= 2).then(|| GeneratedColumn {
                expression: generated_expression(table_sql, &column.name),
                stored: column.hidden == 3,
            });
            StructureColumn {
                name: column.name,
                data_type: column.data_type,
                nullable: !column.not_null && !is_primary_key,
                default: column.default,
                comment: None,
                identity: numbers_itself.then_some(ColumnIdentity::AutoIncrement),
                generated,
                on_update: None,
                collation: None,
                is_primary_key,
            }
        })
        .collect()
}

fn indexes(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<(Vec<TableIndex>, Vec<UniqueConstraint>), DriverError> {
    let listed = query(
        connection,
        "SELECT name, \"unique\", origin, partial FROM pragma_index_list(?1, ?2) ORDER BY name",
        params![table, schema],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, bool>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, bool>(3)?,
            ))
        },
    )?;
    let mut indexes = Vec::new();
    let mut uniques = Vec::new();
    for (name, unique, origin, partial) in listed {
        let columns = query(
            connection,
            "SELECT name, \"desc\" FROM pragma_index_xinfo(?1, ?2) WHERE key = 1 ORDER BY seqno",
            params![name, schema],
            |row| {
                let column: Option<String> = row.get(0)?;
                let descending: bool = row.get(1)?;
                let column = column.unwrap_or_else(|| "(expression)".to_owned());
                Ok(if descending {
                    format!("{column} DESC")
                } else {
                    column
                })
            },
        )?;
        if origin == "u" {
            uniques.push(UniqueConstraint {
                name: name.clone(),
                columns: columns.clone(),
            });
        }
        let predicate = if partial {
            index_predicate(connection, schema, &name)?
        } else {
            None
        };
        indexes.push(TableIndex {
            name,
            columns,
            unique,
            primary: origin == "pk",
            method: "btree".to_owned(),
            predicate,
        });
    }
    Ok((indexes, uniques))
}

/// The `WHERE` of a partial index, from its `CREATE INDEX`.
fn index_predicate(
    connection: &Connection,
    schema: &str,
    index: &str,
) -> Result<Option<String>, DriverError> {
    let sql = query(
        connection,
        &format!(
            "SELECT coalesce(sql, '') FROM {} WHERE type = 'index' AND name = ?1",
            catalog_of(schema)
        ),
        params![index],
        |row| row.get::<_, String>(0),
    )?;
    Ok(sql.first().and_then(|sql| {
        let at = sql.to_lowercase().rfind(" where ")?;
        Some(sql[at + " where ".len()..].trim().to_owned())
    }))
}

fn referential_action(text: &str) -> ReferentialAction {
    match text.to_ascii_uppercase().as_str() {
        "RESTRICT" => ReferentialAction::Restrict,
        "CASCADE" => ReferentialAction::Cascade,
        "SET NULL" => ReferentialAction::SetNull,
        "SET DEFAULT" => ReferentialAction::SetDefault,
        _ => ReferentialAction::NoAction,
    }
}

/// The parsed `CREATE TABLE` of `table`; `None` for a statement it cannot read, such as a virtual table's.
fn create_statement(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<Option<CreateTable>, DriverError> {
    let sql = query(
        connection,
        &format!(
            "SELECT coalesce(sql, '') FROM {} WHERE type = 'table' AND name = ?1",
            catalog_of(schema)
        ),
        params![table],
        |row| row.get::<_, String>(0),
    )?;
    Ok(sql.first().and_then(|sql| CreateTable::parse(sql).ok()))
}

/// The `CHECK`s of `table`, sorted by name. No pragma lists them, so they come from its `CREATE TABLE`, and one
/// without a name gets a stable one from its position.
fn checks(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<Vec<CheckConstraint>, DriverError> {
    let mut checks: Vec<CheckConstraint> = create_statement(connection, schema, table)?
        .map(|statement| statement.checks())
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(index, (name, expression))| CheckConstraint {
            name: name.unwrap_or_else(|| format!("{table}_check_{}", index + 1)),
            expression,
        })
        .collect();
    checks.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(checks)
}

/// The foreign keys declared on `table`. SQLite's pragma gives no constraint names: a named one is read from
/// the `CREATE TABLE`, and any other gets a stable name from its table and columns. A key that names no target columns references the target's primary key.
fn foreign_keys(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<Vec<ForeignKey>, DriverError> {
    let rows = query(
        connection,
        "SELECT id, \"table\", \"from\", \"to\", on_update, on_delete \
         FROM pragma_foreign_key_list(?1, ?2) ORDER BY id, seq",
        params![table, schema],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        },
    )?;
    let mut grouped: BTreeMap<i64, ForeignKey> = BTreeMap::new();
    let mut implicit = Vec::new();
    for (id, target, from, to, on_update, on_delete) in rows {
        let key = grouped.entry(id).or_insert_with(|| ForeignKey {
            name: String::new(),
            schema: schema.to_owned(),
            table: table.to_owned(),
            columns: Vec::new(),
            referenced_schema: schema.to_owned(),
            referenced_table: target,
            referenced_columns: Vec::new(),
            on_update: referential_action(&on_update),
            on_delete: referential_action(&on_delete),
        });
        key.columns.push(from);
        match to {
            Some(to) => key.referenced_columns.push(to),
            None => implicit.push(id),
        }
    }
    for id in implicit {
        if let Some(key) = grouped.get_mut(&id)
            && key.referenced_columns.is_empty()
        {
            key.referenced_columns =
                primary_key_columns(&raw_columns(connection, schema, &key.referenced_table)?);
        }
    }
    let statement = create_statement(connection, schema, table)?;
    let mut keys: Vec<ForeignKey> = grouped.into_values().collect();
    for key in &mut keys {
        key.name = statement
            .as_ref()
            .and_then(|statement| statement.foreign_key_name(&key.columns))
            .unwrap_or_else(|| format!("{}_{}_fkey", key.table, key.columns.join("_")));
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

fn triggers(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<Vec<TableTrigger>, DriverError> {
    query(
        connection,
        &format!(
            "SELECT name, coalesce(sql, '') FROM {} WHERE type = 'trigger' AND tbl_name = ?1 \
             ORDER BY name",
            catalog_of(schema)
        ),
        params![table],
        |row| {
            let name: String = row.get(0)?;
            let definition: String = row.get(1)?;
            let (timing, events) = trigger_shape(&definition);
            Ok(TableTrigger {
                name,
                timing,
                events,
                for_each_row: true,
                definition,
            })
        },
    )
}

/// When a trigger fires and on what, from the words of its `CREATE TRIGGER` before `ON`. SQLite's default
/// timing is `BEFORE`, and all its triggers are row triggers.
fn trigger_shape(definition: &str) -> (TriggerTiming, Vec<TriggerEvent>) {
    let upper = definition.to_ascii_uppercase();
    let words: Vec<&str> = upper
        .split_whitespace()
        .take_while(|word| *word != "ON")
        .collect();
    let timing = if words.contains(&"INSTEAD") {
        TriggerTiming::InsteadOf
    } else if words.contains(&"AFTER") {
        TriggerTiming::After
    } else {
        TriggerTiming::Before
    };
    let events = [
        ("INSERT", TriggerEvent::Insert),
        ("UPDATE", TriggerEvent::Update),
        ("DELETE", TriggerEvent::Delete),
    ]
    .into_iter()
    .filter(|(word, _)| words.contains(word))
    .map(|(_, event)| event)
    .collect();
    (timing, events)
}

/// The `SELECT` of a `CREATE VIEW`.
fn view_select(sql: &str) -> Option<String> {
    let lower = sql.to_lowercase();
    let at = lower.find(" as ")?;
    Some(sql[at + " as ".len()..].trim().to_owned())
}

/// The statements that recreate `table`: its own, then its indexes and triggers. Automatic indexes have none.
fn ddl_of(connection: &Connection, schema: &str, table: &str) -> Result<String, DriverError> {
    let statements = query(
        connection,
        &format!(
            "SELECT sql FROM {} WHERE tbl_name = ?1 AND sql IS NOT NULL \
             ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'view' THEN 0 WHEN 'index' THEN 1 ELSE 2 END, name",
            catalog_of(schema)
        ),
        params![table],
        |row| row.get::<_, String>(0),
    )?;
    Ok(statements
        .into_iter()
        .map(|statement| format!("{statement};"))
        .collect::<Vec<_>>()
        .join("\n\n"))
}

fn read_structure(
    connection: &Connection,
    schema: &str,
    table: &str,
) -> Result<TableStructure, DriverError> {
    let all = relations(connection, schema)?;
    let Some(relation) = all
        .iter()
        .find(|relation| relation.name.eq_ignore_ascii_case(table))
    else {
        return Err(DriverError::Query {
            message: format!("no such table: {table}"),
            code: None,
        });
    };
    let name = &relation.name;
    let columns = raw_columns(connection, schema, name)?;
    let key = primary_key_columns(&columns);
    let (indexes, uniques) = indexes(connection, schema, name)?;
    let mut referenced_by = Vec::new();
    for other in all.iter().filter(|other| other.kind == TableKind::Table) {
        referenced_by.extend(
            foreign_keys(connection, schema, &other.name)?
                .into_iter()
                .filter(|key| key.referenced_table.eq_ignore_ascii_case(name)),
        );
    }
    Ok(TableStructure {
        schema: schema.to_owned(),
        name: name.clone(),
        kind: relation.kind,
        comment: None,
        columns: structure_columns(columns, &relation.sql),
        primary_key: (!key.is_empty()).then(|| PrimaryKey {
            name: "PRIMARY".to_owned(),
            columns: key,
        }),
        indexes,
        foreign_keys: foreign_keys(connection, schema, name)?,
        referenced_by,
        checks: checks(connection, schema, name)?,
        uniques,
        triggers: triggers(connection, schema, name)?,
        view_definition: (relation.kind == TableKind::View)
            .then(|| view_select(&relation.sql))
            .flatten(),
        ddl: ddl_of(connection, schema, name)?,
    })
}

fn read_diagram(connection: &Connection, schema: &str) -> Result<SchemaDiagram, DriverError> {
    let mut tables = Vec::new();
    let mut keys = Vec::new();
    for relation in relations(connection, schema)? {
        let columns = raw_columns(connection, schema, &relation.name)?;
        let key = primary_key_columns(&columns);
        let (indexes, _) = indexes(connection, schema, &relation.name)?;
        if relation.kind == TableKind::Table {
            keys.extend(foreign_keys(connection, schema, &relation.name)?);
        }
        tables.push(DiagramTable {
            columns: structure_columns(columns, &relation.sql),
            name: relation.name,
            kind: relation.kind,
            comment: None,
            primary_key: (!key.is_empty()).then(|| PrimaryKey {
                name: "PRIMARY".to_owned(),
                columns: key,
            }),
            indexes,
        });
    }
    Ok(SchemaDiagram {
        schema: schema.to_owned(),
        tables,
        foreign_keys: keys,
    })
}

#[async_trait]
impl SchemaIntrospector for SqliteSession {
    async fn schema(&self) -> Result<SchemaTree, DriverError> {
        self.with_connection(|connection| {
            let tables = relations(connection, MAIN)?
                .into_iter()
                .map(|relation| TableNode {
                    name: relation.name,
                    kind: relation.kind,
                })
                .collect();
            Ok(SchemaTree {
                schemas: vec![SchemaNode {
                    name: MAIN.to_owned(),
                    tables,
                }],
            })
        })
        .await
    }

    async fn columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>, DriverError> {
        let (schema, table) = (schema.to_owned(), table.to_owned());
        self.with_connection(move |connection| {
            Ok(raw_columns(connection, &schema, &table)?
                .into_iter()
                .map(|column| ColumnMeta {
                    nullable: Some(!column.not_null && column.key_position == 0),
                    is_primary_key: column.key_position > 0,
                    name: column.name,
                    type_name: column.data_type,
                    source: None,
                })
                .collect())
        })
        .await
    }
}

#[async_trait]
impl TableStructureReader for SqliteSession {
    async fn table_structure(
        &self,
        schema: &str,
        table: &str,
    ) -> Result<TableStructure, DriverError> {
        let (schema, table) = (schema.to_owned(), table.to_owned());
        self.with_connection(move |connection| read_structure(connection, &schema, &table))
            .await
    }

    async fn schema_diagram(&self, schema: &str) -> Result<SchemaDiagram, DriverError> {
        let schema = schema.to_owned();
        self.with_connection(move |connection| read_diagram(connection, &schema))
            .await
    }
}

#[async_trait]
impl SchemaObjectReader for SqliteSession {
    /// SQLite has no routines, sequences, enum types or events.
    async fn schema_objects(&self, _schema: &str) -> Result<SchemaObjects, DriverError> {
        Ok(SchemaObjects::default())
    }

    /// Only triggers: SQLite has no other schema objects with a definition of their own.
    async fn object_definition(
        &self,
        schema: &str,
        object: &SchemaObjectRef,
    ) -> Result<String, DriverError> {
        if object.kind != SchemaObjectKind::Trigger {
            return Err(DriverError::Query {
                message: format!("SQLite has no object {object:?}"),
                code: None,
            });
        }
        let schema = schema.to_owned();
        let name = object.name.clone();
        self.with_connection(move |connection| trigger_definition(connection, &schema, &name))
            .await
    }
}

/// The `CREATE TRIGGER` statement SQLite stored for trigger `name`, ending in `;`.
fn trigger_definition(
    connection: &Connection,
    schema: &str,
    name: &str,
) -> Result<String, DriverError> {
    let found = query(
        connection,
        &format!(
            "SELECT coalesce(sql, '') FROM {} WHERE type = 'trigger' AND name = ?1",
            catalog_of(schema)
        ),
        params![name],
        |row| row.get::<_, String>(0),
    )?;
    let Some(definition) = found.into_iter().next() else {
        return Err(DriverError::Query {
            message: format!("trigger {schema}.{name} does not exist"),
            code: None,
        });
    };
    Ok(format!("{};", definition.trim_end().trim_end_matches(';')))
}

#[async_trait]
impl LoginInspector for SqliteSession {
    /// A file has no logins: whoever opens it gets what the file system allows.
    async fn login_privileges(&self) -> Result<Option<LoginPrivileges>, DriverError> {
        Ok(None)
    }
}

#[async_trait]
impl RowEstimator for SqliteSession {
    /// SQLite keeps no row statistics outside `ANALYZE`'s optional `sqlite_stat1`, so a table tab shows
    /// nothing until the rows are counted.
    async fn estimated_row_count(
        &self,
        _schema: &str,
        _table: &str,
    ) -> Result<Option<u64>, DriverError> {
        Ok(None)
    }
}

#[async_trait]
impl DatabaseCatalog for SqliteSession {
    /// The file is the only database.
    async fn list_databases(&self) -> Result<Vec<DatabaseInfo>, DriverError> {
        let name = Path::new(&self.path).file_name().map_or_else(
            || self.path.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
        Ok(vec![DatabaseInfo {
            name,
            is_system: false,
            is_current: true,
        }])
    }
}
