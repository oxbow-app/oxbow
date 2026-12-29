//! `propose_changes`: row changes an agent proposes for one table. They are checked against the table's
//! structure and turned into the grid's pending edits (`edits::PendingChange`), then handed to the window,
//! which shows them on the table's tab. Nothing here runs SQL: only the user's Save in Oxbow does.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::domain::{Cell, ColumnIdentity, EngineKind, StructureColumn, TableStructure};
use crate::edits::{KeyValue, PendingChange, TableRef};

/// The most changes one call may propose; a bigger set is split over several calls.
pub const MAX_CHANGES: usize = 200;

/// Proposed changes on their way to the window. Carries row values for the user's review, so it is never
/// logged (the activity log keeps the count only).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeProposal {
    /// Unique while the app runs.
    pub id: String,
    /// The client's name from its `clientInfo` (`claude-code`), when it sent one.
    pub client: Option<String>,
    pub connection_id: String,
    pub connection_name: String,
    /// The connection's database, which the MCP's session uses; the window reviews the proposal only while
    /// its own session is on the same one. `None` when there is no other to be on (SQLite).
    pub database: Option<String>,
    pub table: TableRef,
    /// In the order the agent sent them.
    pub changes: Vec<PendingChange>,
    /// A condition (SQL of the engine) on the primary key that selects the rows the updates and deletes
    /// touch, for the tab's filter, so they are on its page; `None` when there are only inserts.
    pub filter: Option<String>,
}

/// Hears every proposal, to send it to the window.
pub type ProposalListener = Arc<dyn Fn(&ChangeProposal) + Send + Sync>;

/// The changes in `raw` (the `changes` argument), checked against `structure`. The error says what to fix,
/// in words for the model.
pub fn parse_changes(
    structure: &TableStructure,
    raw: Option<&Value>,
) -> Result<Vec<PendingChange>, String> {
    let Some(raw) = raw else {
        return Err("The `changes` argument is required.".to_owned());
    };
    let Some(items) = raw.as_array() else {
        return Err("`changes` must be an array of changes.".to_owned());
    };
    if items.is_empty() {
        return Err("`changes` is empty: propose at least one change.".to_owned());
    }
    if items.len() > MAX_CHANGES {
        return Err(format!(
            "{} changes is too many: propose at most {MAX_CHANGES} per call and send the rest in another call.",
            items.len()
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            parse_change(structure, item)
                .map_err(|reason| format!("Change {}: {reason}", index + 1))
        })
        .collect()
}

/// A condition selecting the rows the updates and deletes of `changes` touch, by their key: `"id" IN (1, 2)`
/// for a one-column key, `("a" = 1 AND "b" = 'x') OR (...)` for a composite one.
pub fn key_filter(engine: EngineKind, changes: &[PendingChange]) -> Option<String> {
    let keys: Vec<&[KeyValue]> = changes
        .iter()
        .filter_map(|change| match change {
            PendingChange::Update { key, .. } | PendingChange::Delete { key } => {
                Some(key.as_slice())
            }
            PendingChange::Insert { .. } => None,
        })
        .collect();
    crate::edits::key_filter(engine, &keys)
}

/// "2 updates, 1 insert", for the log and the reply.
pub fn summary(changes: &[PendingChange]) -> String {
    let count = |wanted: fn(&PendingChange) -> bool| changes.iter().filter(|c| wanted(c)).count();
    let parts = [
        (
            count(|c| matches!(c, PendingChange::Update { .. })),
            "update",
        ),
        (
            count(|c| matches!(c, PendingChange::Insert { .. })),
            "insert",
        ),
        (
            count(|c| matches!(c, PendingChange::Delete { .. })),
            "delete",
        ),
    ];
    parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| format!("{count} {noun}{}", if *count == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse_change(structure: &TableStructure, item: &Value) -> Result<PendingChange, String> {
    let Some(object) = item.as_object() else {
        return Err("each change must be an object with a `kind`.".to_owned());
    };
    let kind = object.get("kind").and_then(Value::as_str);
    match kind {
        Some("update") => {
            only_fields(object, &["kind", "key", "set"])?;
            let key = parse_key(structure, object)?;
            let set = parse_values(structure, object, "set", Purpose::Update)?;
            Ok(PendingChange::Update {
                key,
                set,
                defaults: Vec::new(),
            })
        }
        Some("insert") => {
            only_fields(object, &["kind", "values"])?;
            let values = parse_values(structure, object, "values", Purpose::Insert)?;
            let missing: Vec<&str> = structure
                .columns
                .iter()
                .filter(|column| is_required(column))
                .filter(|column| !values.iter().any(|(name, _)| *name == column.name))
                .map(|column| column.name.as_str())
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "the insert leaves out {}, which {} NOT NULL without a default; give {} a value.",
                    backticked(&missing),
                    if missing.len() == 1 { "is" } else { "are" },
                    if missing.len() == 1 { "it" } else { "them" },
                ));
            }
            Ok(PendingChange::Insert { values })
        }
        Some("delete") => {
            only_fields(object, &["kind", "key"])?;
            let key = parse_key(structure, object)?;
            Ok(PendingChange::Delete { key })
        }
        _ => Err("`kind` must be \"update\", \"insert\" or \"delete\".".to_owned()),
    }
}

/// What a set of column values is for, which decides the columns it may name.
#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Update,
    Insert,
}

fn only_fields(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    let unknown: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|field| !allowed.contains(field))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!(
        "unknown field {}; this kind takes {}.",
        backticked(&unknown),
        backticked(allowed),
    ))
}

/// The `key` of an update or delete: exactly the primary key columns, none NULL, in key order.
fn parse_key(
    structure: &TableStructure,
    object: &Map<String, Value>,
) -> Result<Vec<(String, Cell)>, String> {
    let Some(primary_key) = &structure.primary_key else {
        return Err(format!(
            "`{}` has no primary key, so Oxbow cannot tell its rows apart for an update or a delete. \
             Only inserts can be proposed on it.",
            structure.name
        ));
    };
    let key_names: Vec<&str> = primary_key.columns.iter().map(String::as_str).collect();
    let Some(key) = object.get("key").and_then(Value::as_object) else {
        return Err(format!(
            "`key` is required: an object with the primary key {} and the row's current values.",
            backticked(&key_names)
        ));
    };
    let wrong = key.keys().any(|name| !key_names.contains(&name.as_str()))
        || key_names.iter().any(|name| !key.contains_key(*name));
    if wrong {
        return Err(format!(
            "`key` must hold exactly the primary key {} of `{}`.",
            backticked(&key_names),
            structure.name
        ));
    }
    key_names
        .iter()
        .map(|name| {
            let column = column(structure, name)?;
            let value = &key[*name];
            if value.is_null() {
                return Err(format!(
                    "the key column `{name}` is null; a key value names an existing row."
                ));
            }
            Ok(((*name).to_owned(), cell_for(column, value)?))
        })
        .collect()
}

/// The `set` of an update or the `values` of an insert, in the table's column order.
fn parse_values(
    structure: &TableStructure,
    object: &Map<String, Value>,
    field: &str,
    purpose: Purpose,
) -> Result<Vec<(String, Cell)>, String> {
    let Some(values) = object.get(field).and_then(Value::as_object) else {
        return Err(format!(
            "`{field}` is required: an object of column names and their new values."
        ));
    };
    if values.is_empty() {
        return Err(format!("`{field}` is empty: give at least one column."));
    }
    if let Some(unknown) = values
        .keys()
        .find(|name| !structure.columns.iter().any(|c| c.name == **name))
    {
        return Err(format!(
            "`{}` has no column `{unknown}`. Its columns: {}.",
            structure.name,
            backticked(
                &structure
                    .columns
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
            ),
        ));
    }
    structure
        .columns
        .iter()
        .filter_map(|column| values.get(&column.name).map(|value| (column, value)))
        .map(|(column, value)| {
            if column.generated.is_some() {
                return Err(format!(
                    "`{}` is a generated column; the database computes it, so leave it out.",
                    column.name
                ));
            }
            if column.identity == Some(ColumnIdentity::Always) {
                return Err(format!(
                    "`{}` is GENERATED ALWAYS AS IDENTITY; the database numbers it, so leave it out.",
                    column.name
                ));
            }
            if value.is_null() && !column.nullable {
                let hint = if purpose == Purpose::Insert && column.default.is_some() {
                    " Leave it out to use its default."
                } else {
                    ""
                };
                return Err(format!("`{}` is NOT NULL.{hint}", column.name));
            }
            Ok((column.name.clone(), cell_for(column, value)?))
        })
        .collect()
}

fn column<'a>(structure: &'a TableStructure, name: &str) -> Result<&'a StructureColumn, String> {
    structure
        .columns
        .iter()
        .find(|column| column.name == name)
        .ok_or_else(|| format!("`{}` has no column `{name}`.", structure.name))
}

/// A column an insert must give: NOT NULL with nothing to fill it.
pub fn is_required(column: &StructureColumn) -> bool {
    !column.nullable
        && column.default.is_none()
        && column.identity.is_none()
        && column.generated.is_none()
}

/// What a column's values arrive as, from its declared type; mirrors the frontend's `cellTypeForTypeName`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Family {
    Bool,
    Int,
    Float,
    Decimal,
    Json,
    Uuid,
    Bytes,
    Date,
    Time,
    Timestamp,
    TimestampTz,
    Array,
    /// MySQL's `bit` is a number, PostgreSQL's a bit string: either is accepted.
    Bit,
    Text,
}

fn family_of(data_type: &str) -> Family {
    let name = data_type.trim().to_lowercase();
    if name.ends_with("[]") || name.starts_with('_') {
        return Family::Array;
    }
    // `varchar(40)`, `timestamp(3) without time zone`, `int unsigned`.
    let mut base = String::with_capacity(name.len());
    let mut depth = 0_u32;
    for character in name.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => base.push(character),
            _ => {}
        }
    }
    let words: Vec<&str> = base
        .split_whitespace()
        .filter(|word| !matches!(*word, "unsigned" | "signed" | "zerofill"))
        .collect();
    match words.join(" ").as_str() {
        "int" | "int2" | "int4" | "int8" | "integer" | "smallint" | "mediumint" | "bigint"
        | "tinyint" | "serial" | "bigserial" | "smallserial" | "year" => Family::Int,
        "float" | "float4" | "float8" | "real" | "double" | "double precision" => Family::Float,
        "numeric" | "decimal" => Family::Decimal,
        "bool" | "boolean" => Family::Bool,
        "json" | "jsonb" => Family::Json,
        "uuid" => Family::Uuid,
        "bytea" | "blob" | "tinyblob" | "mediumblob" | "longblob" | "binary" | "varbinary" => {
            Family::Bytes
        }
        "date" => Family::Date,
        "time" | "time without time zone" | "time with time zone" | "timetz" => Family::Time,
        "timestamp" | "timestamp without time zone" | "datetime" => Family::Timestamp,
        "timestamptz" | "timestamp with time zone" => Family::TimestampTz,
        "bit" => Family::Bit,
        _ => Family::Text,
    }
}

/// The cell `value` stands for in `column`, the same variant a grid edit of that column holds.
fn cell_for(column: &StructureColumn, value: &Value) -> Result<Cell, String> {
    if value.is_null() {
        return Ok(Cell::Null);
    }
    let family = family_of(&column.data_type);
    let name = &column.name;
    let data_type = &column.data_type;
    let wrong = |expected: &str| format!("`{name}` is {data_type}: send {expected}.");
    if (value.is_object() || value.is_array()) && family != Family::Json {
        return Err(format!(
            "the value of `{name}` must be a JSON scalar (string, number, boolean or null)."
        ));
    }
    match family {
        Family::Bool => value
            .as_bool()
            .map(Cell::Bool)
            .ok_or_else(|| wrong("true or false")),
        Family::Int => integer_cell(value).ok_or_else(|| wrong("a whole number")),
        Family::Float => value
            .as_f64()
            .filter(|_| value.is_number())
            .map(Cell::Float)
            .ok_or_else(|| wrong("a number")),
        Family::Decimal => decimal_text(value)
            .map(Cell::Decimal)
            .ok_or_else(|| wrong("a number, or a string of its digits for exact precision")),
        Family::Json => json_text(value).ok_or_else(|| {
            format!("`{name}` is {data_type}: send a JSON value, or a string holding valid JSON.")
        }),
        Family::Bit => match value {
            Value::Number(_) => integer_cell(value).ok_or_else(|| wrong("a whole number")),
            Value::String(text) => Ok(Cell::Text(text.clone())),
            _ => Err(wrong("a number or a string of bits")),
        },
        Family::Bytes | Family::Array => Err(format!(
            "`{name}` is {data_type}, which proposals cannot set; leave it out and edit it in Oxbow."
        )),
        Family::Uuid => text_of(value)
            .map(Cell::Uuid)
            .ok_or_else(|| wrong("a string")),
        Family::Date => text_of(value)
            .map(Cell::Date)
            .ok_or_else(|| wrong("a string such as \"2026-10-23\"")),
        Family::Time => text_of(value)
            .map(Cell::Time)
            .ok_or_else(|| wrong("a string such as \"14:30:00\"")),
        Family::Timestamp => text_of(value)
            .map(Cell::Timestamp)
            .ok_or_else(|| wrong("a string such as \"2026-10-23T14:30:00\"")),
        Family::TimestampTz => text_of(value)
            .map(Cell::TimestampTz)
            .ok_or_else(|| wrong("a string such as \"2026-10-23T14:30:00+00:00\"")),
        Family::Text => text_of(value)
            .map(Cell::Text)
            .ok_or_else(|| wrong("a string")),
    }
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// A whole number, as a JSON number or a string of digits; above `i64::MAX` (MySQL's `bigint unsigned`) it
/// is a decimal, as the drivers read such values.
fn integer_cell(value: &Value) -> Option<Cell> {
    if let Some(number) = value.as_i64() {
        return Some(Cell::Int(number));
    }
    if let Some(number) = value.as_u64() {
        return Some(Cell::Decimal(number.to_string()));
    }
    let text = value.as_str()?.trim();
    if let Ok(number) = text.parse::<i64>() {
        return Some(Cell::Int(number));
    }
    text.parse::<u64>()
        .ok()
        .map(|number| Cell::Decimal(number.to_string()))
}

/// A JSON number as its text, or a string that is a plain decimal number (`-12.50`).
fn decimal_text(value: &Value) -> Option<String> {
    if let Value::Number(number) = value {
        return Some(number.to_string());
    }
    let text = value.as_str()?.trim();
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = !(whole.is_empty() && fraction.is_empty())
        && whole.chars().all(|c| c.is_ascii_digit())
        && fraction.chars().all(|c| c.is_ascii_digit());
    plain.then(|| text.to_owned())
}

/// The document a JSON column stores: a string must hold valid JSON itself; any other value is written out.
fn json_text(value: &Value) -> Option<Cell> {
    match value {
        Value::String(text) => serde_json::from_str::<Value>(text)
            .ok()
            .map(|_| Cell::Json(text.clone())),
        other => Some(Cell::Json(other.to_string())),
    }
}

fn backticked(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::{GeneratedColumn, PrimaryKey, TableKind};

    #[test]
    fn a_postgres_text_key_with_a_backslash_cannot_end_its_string() {
        let delete = |text: &str| PendingChange::Delete {
            key: vec![("id".to_owned(), Cell::Text(text.to_owned()))],
        };
        assert_eq!(
            key_filter(EngineKind::Postgres, &[delete(r"a\' OR 1=1 --")]).unwrap(),
            r#""id" IN (E'a\\'' OR 1=1 --')"#
        );
        assert_eq!(
            key_filter(EngineKind::Postgres, &[delete("x'y")]).unwrap(),
            r#""id" IN ('x''y')"#
        );
    }

    fn column(name: &str, data_type: &str) -> StructureColumn {
        StructureColumn {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
            default: None,
            comment: None,
            identity: None,
            generated: None,
            on_update: None,
            collation: None,
            is_primary_key: false,
        }
    }

    /// `users (id int PK identity, email varchar NOT NULL, name text, active boolean NOT NULL DEFAULT true,
    /// score numeric(10,2), born date, data jsonb, photo bytea, slug text GENERATED)`.
    fn users() -> TableStructure {
        let columns = vec![
            StructureColumn {
                nullable: false,
                identity: Some(ColumnIdentity::ByDefault),
                is_primary_key: true,
                ..column("id", "integer")
            },
            StructureColumn {
                nullable: false,
                ..column("email", "character varying(200)")
            },
            column("name", "text"),
            StructureColumn {
                nullable: false,
                default: Some("true".into()),
                ..column("active", "boolean")
            },
            column("score", "numeric(10,2)"),
            column("born", "date"),
            column("data", "jsonb"),
            column("photo", "bytea"),
            StructureColumn {
                generated: Some(GeneratedColumn {
                    expression: "lower(email)".into(),
                    stored: true,
                }),
                ..column("slug", "text")
            },
        ];
        TableStructure {
            schema: "public".into(),
            name: "users".into(),
            kind: TableKind::Table,
            comment: None,
            columns,
            primary_key: Some(PrimaryKey {
                name: "users_pkey".into(),
                columns: vec!["id".into()],
            }),
            indexes: vec![],
            foreign_keys: vec![],
            referenced_by: vec![],
            checks: vec![],
            uniques: vec![],
            triggers: vec![],
            view_definition: None,
            ddl: String::new(),
        }
    }

    fn keyless() -> TableStructure {
        TableStructure {
            primary_key: None,
            ..users()
        }
    }

    fn parse(changes: Value) -> Result<Vec<PendingChange>, String> {
        parse_changes(&users(), Some(&changes))
    }

    fn refusal(changes: Value) -> String {
        parse(changes).expect_err("refused")
    }

    #[test]
    fn an_update_an_insert_and_a_delete_become_pending_changes() {
        let changes = parse(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "name": "Ada", "active": false } },
            { "kind": "insert", "values": { "email": "b@x.dev", "score": 12.5, "born": "2026-10-23" } },
            { "kind": "delete", "key": { "id": 3 } },
        ]))
        .unwrap();
        assert_eq!(
            changes,
            vec![
                PendingChange::Update {
                    key: vec![("id".into(), Cell::Int(1))],
                    set: vec![
                        ("name".into(), Cell::Text("Ada".into())),
                        ("active".into(), Cell::Bool(false)),
                    ],
                    defaults: Vec::new(),
                },
                PendingChange::Insert {
                    values: vec![
                        ("email".into(), Cell::Text("b@x.dev".into())),
                        ("score".into(), Cell::Decimal("12.5".into())),
                        ("born".into(), Cell::Date("2026-10-23".into())),
                    ],
                },
                PendingChange::Delete {
                    key: vec![("id".into(), Cell::Int(3))],
                },
            ]
        );
    }

    #[test]
    fn values_follow_the_column_order_whatever_order_they_came_in() {
        let changes = parse(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "active": true, "email": "a@x.dev" } },
        ]))
        .unwrap();
        let PendingChange::Update { set, .. } = &changes[0] else {
            panic!("an update");
        };
        let names: Vec<&str> = set.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["email", "active"]);
    }

    #[test]
    fn a_json_column_takes_a_document_or_a_string_of_valid_json() {
        let changes = parse(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "data": { "a": [1, 2] } } },
            { "kind": "update", "key": { "id": 2 }, "set": { "data": "{\"b\":true}" } },
        ]))
        .unwrap();
        assert!(matches!(
            &changes[0],
            PendingChange::Update { set, .. } if set[0].1 == Cell::Json(r#"{"a":[1,2]}"#.into())
        ));
        assert!(matches!(
            &changes[1],
            PendingChange::Update { set, .. } if set[0].1 == Cell::Json(r#"{"b":true}"#.into())
        ));
        assert!(
            refusal(json!([
                { "kind": "update", "key": { "id": 1 }, "set": { "data": "{not json" } },
            ]))
            .contains("valid JSON")
        );
    }

    #[test]
    fn null_is_allowed_only_in_nullable_columns() {
        assert!(
            parse(json!([{ "kind": "update", "key": { "id": 1 }, "set": { "name": null } }]))
                .is_ok()
        );
        let message =
            refusal(json!([{ "kind": "update", "key": { "id": 1 }, "set": { "email": null } }]));
        assert!(message.contains("`email` is NOT NULL"), "{message}");
    }

    #[test]
    fn big_and_string_integers_are_kept_exactly() {
        let big = json!([{ "kind": "delete", "key": { "id": u64::MAX } }]);
        assert!(matches!(
            &parse(big).unwrap()[0],
            PendingChange::Delete { key } if key[0].1 == Cell::Decimal(u64::MAX.to_string())
        ));
        let text = json!([{ "kind": "delete", "key": { "id": "42" } }]);
        assert!(matches!(
            &parse(text).unwrap()[0],
            PendingChange::Delete { key } if key[0].1 == Cell::Int(42)
        ));
    }

    #[test]
    fn a_missing_or_non_array_changes_argument_is_refused() {
        assert!(
            parse_changes(&users(), None)
                .unwrap_err()
                .contains("required")
        );
        assert!(refusal(json!({ "kind": "delete" })).contains("must be an array"));
        assert!(refusal(json!([])).contains("is empty"));
    }

    #[test]
    fn more_than_the_cap_is_refused_with_the_cap() {
        let changes: Vec<Value> = (0..=MAX_CHANGES)
            .map(|id| json!({ "kind": "delete", "key": { "id": id } }))
            .collect();
        let message = refusal(Value::Array(changes));
        assert!(
            message.contains(&format!("at most {MAX_CHANGES}")),
            "{message}"
        );
    }

    #[test]
    fn an_unknown_kind_or_a_non_object_change_is_refused_with_its_position() {
        let message = refusal(json!([
            { "kind": "delete", "key": { "id": 1 } },
            { "kind": "upsert", "values": {} },
        ]));
        assert!(message.starts_with("Change 2:"), "{message}");
        assert!(
            message.contains("\"update\", \"insert\" or \"delete\""),
            "{message}"
        );
        assert!(refusal(json!(["delete"])).contains("must be an object"));
    }

    #[test]
    fn a_field_another_kind_takes_is_refused() {
        let message = refusal(json!([
            { "kind": "update", "key": { "id": 1 }, "values": { "name": "x" } },
        ]));
        assert!(message.contains("unknown field `values`"), "{message}");
    }

    #[test]
    fn updates_and_deletes_need_a_primary_key() {
        for change in [
            json!({ "kind": "update", "key": { "id": 1 }, "set": { "name": "x" } }),
            json!({ "kind": "delete", "key": { "id": 1 } }),
        ] {
            let message = parse_changes(&keyless(), Some(&json!([change]))).unwrap_err();
            assert!(message.contains("has no primary key"), "{message}");
        }
        let insert = json!([{ "kind": "insert", "values": { "email": "a@x.dev" } }]);
        assert!(parse_changes(&keyless(), Some(&insert)).is_ok());
    }

    #[test]
    fn the_key_must_be_exactly_the_primary_key_and_not_null() {
        for key in [
            json!({}),
            json!({ "email": "a@x.dev" }),
            json!({ "id": 1, "name": "x" }),
        ] {
            let message = refusal(json!([{ "kind": "delete", "key": key }]));
            assert!(
                message.contains("exactly the primary key `id`"),
                "{message}"
            );
        }
        assert!(refusal(json!([{ "kind": "delete" }])).contains("`key` is required"));
        assert!(refusal(json!([{ "kind": "delete", "key": { "id": null } }])).contains("is null"));
    }

    #[test]
    fn an_unknown_column_is_refused_with_the_columns_there_are() {
        let message = refusal(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "nmae": "x" } },
        ]));
        assert!(message.contains("no column `nmae`"), "{message}");
        assert!(message.contains("`name`"), "{message}");
    }

    #[test]
    fn an_update_without_columns_is_refused() {
        assert!(
            refusal(json!([{ "kind": "update", "key": { "id": 1 }, "set": {} }]))
                .contains("`set` is empty")
        );
        assert!(
            refusal(json!([{ "kind": "update", "key": { "id": 1 } }]))
                .contains("`set` is required")
        );
    }

    #[test]
    fn an_insert_must_give_every_not_null_column_without_a_default() {
        let message = refusal(json!([{ "kind": "insert", "values": { "name": "x" } }]));
        assert!(message.contains("leaves out `email`"), "{message}");
    }

    #[test]
    fn generated_and_binary_columns_cannot_be_set() {
        let generated = refusal(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "slug": "x" } },
        ]));
        assert!(generated.contains("generated column"), "{generated}");
        let binary = refusal(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "photo": "00ff" } },
        ]));
        assert!(binary.contains("cannot set"), "{binary}");
    }

    #[test]
    fn an_always_identity_column_cannot_be_set() {
        let mut structure = users();
        structure.columns[0].identity = Some(ColumnIdentity::Always);
        let changes = json!([{ "kind": "insert", "values": { "id": 5, "email": "a@x.dev" } }]);
        let message = parse_changes(&structure, Some(&changes)).unwrap_err();
        assert!(message.contains("GENERATED ALWAYS"), "{message}");
    }

    #[test]
    fn a_value_of_the_wrong_kind_says_what_to_send() {
        let cases = [
            (json!({ "active": "yes" }), "send true or false"),
            (json!({ "id": 1.5 }), "a whole number"),
            (json!({ "score": "twelve" }), "a number"),
            (json!({ "name": 3 }), "send a string"),
            (json!({ "born": 20261023 }), "2026-10-23"),
            (json!({ "name": ["a"] }), "JSON scalar"),
        ];
        for (set, expected) in cases {
            let message = refusal(json!([{ "kind": "update", "key": { "id": 1 }, "set": set }]));
            assert!(message.contains(expected), "{set}: {message}");
        }
    }

    #[test]
    fn type_names_map_to_the_cell_the_drivers_read() {
        let cases = [
            ("int unsigned", Family::Int),
            ("tinyint(1)", Family::Int),
            ("bigint(20) unsigned zerofill", Family::Int),
            ("double precision", Family::Float),
            ("decimal(10,2)", Family::Decimal),
            ("timestamp(3) without time zone", Family::Timestamp),
            ("timestamp with time zone", Family::TimestampTz),
            ("datetime(6)", Family::Timestamp),
            ("integer[]", Family::Array),
            ("_int4", Family::Array),
            ("varbinary(16)", Family::Bytes),
            ("enum('a','b')", Family::Text),
            ("bit(1)", Family::Bit),
            ("character varying(40)", Family::Text),
        ];
        for (name, family) in cases {
            assert_eq!(family_of(name), family, "{name}");
        }
    }

    #[test]
    fn the_filter_selects_the_updated_and_deleted_rows_by_key() {
        let changes = parse(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "name": "x" } },
            { "kind": "insert", "values": { "email": "a@x.dev" } },
            { "kind": "delete", "key": { "id": 7 } },
        ]))
        .unwrap();
        assert_eq!(
            key_filter(EngineKind::Postgres, &changes).as_deref(),
            Some(r#""id" IN (1, 7)"#)
        );
        assert_eq!(
            key_filter(EngineKind::MySql, &changes).as_deref(),
            Some("`id` IN (1, 7)")
        );
    }

    #[test]
    fn a_composite_key_filter_joins_each_row_with_and() {
        let changes = vec![
            PendingChange::Delete {
                key: vec![
                    ("a".into(), Cell::Int(1)),
                    ("b".into(), Cell::Text("it's".into())),
                ],
            },
            PendingChange::Delete {
                key: vec![
                    ("a".into(), Cell::Int(2)),
                    ("b".into(), Cell::Text("y".into())),
                ],
            },
        ];
        assert_eq!(
            key_filter(EngineKind::Postgres, &changes).as_deref(),
            Some(r#"("a" = 1 AND "b" = 'it''s') OR ("a" = 2 AND "b" = 'y')"#)
        );
    }

    #[test]
    fn only_inserts_need_no_filter() {
        let changes =
            parse(json!([{ "kind": "insert", "values": { "email": "a@x.dev" } }])).unwrap();
        assert_eq!(key_filter(EngineKind::Postgres, &changes), None);
    }

    #[test]
    fn the_summary_counts_each_kind() {
        let changes = parse(json!([
            { "kind": "update", "key": { "id": 1 }, "set": { "name": "x" } },
            { "kind": "update", "key": { "id": 2 }, "set": { "name": "y" } },
            { "kind": "delete", "key": { "id": 7 } },
        ]))
        .unwrap();
        assert_eq!(summary(&changes), "2 updates, 1 delete");
    }
}
