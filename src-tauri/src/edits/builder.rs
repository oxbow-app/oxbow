use crate::dialects::engine_dialect;
use crate::domain::{Cell, EngineKind};

use super::dialect::Dialect;
use super::{EditError, PendingChange, Statement, TableRef};

/// Builds one parameterized statement per pending change, in order.
///
/// Values are always parameters; identifiers are always quoted. Fails on the first invalid change.
pub fn build_statements(
    engine: EngineKind,
    table: &TableRef,
    changes: &[PendingChange],
) -> Result<Vec<Statement>, EditError> {
    build_in(engine_dialect(engine).statements, table, changes)
}

/// [`build_statements`] with any dialect, so a wrapping dialect can change how values are written.
pub(super) fn build_in(
    dialect: &dyn Dialect,
    table: &TableRef,
    changes: &[PendingChange],
) -> Result<Vec<Statement>, EditError> {
    let table_sql = qualified_table(dialect, table);
    changes
        .iter()
        .map(|change| build_one(dialect, &table_sql, change))
        .collect()
}

fn build_one(
    dialect: &dyn Dialect,
    table_sql: &str,
    change: &PendingChange,
) -> Result<Statement, EditError> {
    match change {
        PendingChange::Update { key, set, defaults } => {
            update(dialect, table_sql, key, set, defaults)
        }
        PendingChange::Insert { values } => Ok(insert(dialect, table_sql, values)),
        PendingChange::Delete { key } => delete(dialect, table_sql, key),
    }
}

fn qualified_table(dialect: &dyn Dialect, table: &TableRef) -> String {
    let name = dialect.quote_identifier(&table.table);
    match &table.schema {
        Some(schema) => format!("{}.{name}", dialect.quote_identifier(schema)),
        None => name,
    }
}

fn update(
    dialect: &dyn Dialect,
    table_sql: &str,
    key: &[(String, Cell)],
    set: &[(String, Cell)],
    defaults: &[String],
) -> Result<Statement, EditError> {
    validate_key(key)?;
    if set.is_empty() && defaults.is_empty() {
        return Err(EditError::EmptySet);
    }
    let mut params = Vec::with_capacity(set.len() + key.len());
    let assignments = comparisons(dialect, set, ", ", &mut params);
    let to_default = defaults
        .iter()
        .map(|column| format!("{} = DEFAULT", dialect.quote_identifier(column)));
    let assignments = std::iter::once(assignments)
        .filter(|values| !values.is_empty())
        .chain(to_default)
        .collect::<Vec<_>>()
        .join(", ");
    let condition = comparisons(dialect, key, " AND ", &mut params);
    Ok(Statement {
        sql: format!("UPDATE {table_sql} SET {assignments} WHERE {condition}"),
        params,
    })
}

/// An insert with no values is a row of defaults (an inserted grid row left untouched).
fn insert(dialect: &dyn Dialect, table_sql: &str, values: &[(String, Cell)]) -> Statement {
    if values.is_empty() {
        return Statement {
            sql: dialect.insert_defaults(table_sql),
            params: Vec::new(),
        };
    }
    let columns = values
        .iter()
        .map(|(column, _)| dialect.quote_identifier(column))
        .collect::<Vec<_>>()
        .join(", ");
    let mut params = Vec::with_capacity(values.len());
    let placeholders = values
        .iter()
        .map(|(_, cell)| bound(dialect, cell, &mut params))
        .collect::<Vec<_>>()
        .join(", ");
    Statement {
        sql: format!("INSERT INTO {table_sql} ({columns}) VALUES ({placeholders})"),
        params,
    }
}

fn delete(
    dialect: &dyn Dialect,
    table_sql: &str,
    key: &[(String, Cell)],
) -> Result<Statement, EditError> {
    validate_key(key)?;
    let mut params = Vec::with_capacity(key.len());
    let condition = comparisons(dialect, key, " AND ", &mut params);
    Ok(Statement {
        sql: format!("DELETE FROM {table_sql} WHERE {condition}"),
        params,
    })
}

fn validate_key(key: &[(String, Cell)]) -> Result<(), EditError> {
    if key.is_empty() {
        return Err(EditError::MissingKey);
    }
    match key.iter().find(|(_, cell)| *cell == Cell::Null) {
        Some((column, _)) => Err(EditError::NullKey {
            column: column.clone(),
        }),
        None => Ok(()),
    }
}

/// Renders `"col" = <placeholder>` pairs joined by `separator`, appending each value to `params`.
/// Placeholder numbers continue from however many parameters `params` already holds.
fn comparisons(
    dialect: &dyn Dialect,
    pairs: &[(String, Cell)],
    separator: &str,
    params: &mut Vec<Cell>,
) -> String {
    pairs
        .iter()
        .map(|(column, cell)| {
            format!(
                "{} = {}",
                dialect.quote_identifier(column),
                bound(dialect, cell, params)
            )
        })
        .collect::<Vec<_>>()
        .join(separator)
}

/// The SQL for `cell` at the next placeholder, appending the parameter the dialect binds for it.
fn bound(dialect: &dyn Dialect, cell: &Cell, params: &mut Vec<Cell>) -> String {
    let (sql, param) = dialect.bind(cell, dialect.placeholder(params.len() + 1));
    params.push(param);
    sql
}

#[cfg(test)]
mod tests {
    use super::*;

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;

    fn table(schema: Option<&str>, name: &str) -> TableRef {
        TableRef {
            schema: schema.map(str::to_owned),
            table: name.to_owned(),
        }
    }

    fn pairs(items: &[(&str, Cell)]) -> Vec<(String, Cell)> {
        items
            .iter()
            .map(|(name, cell)| ((*name).to_owned(), cell.clone()))
            .collect()
    }

    fn one(engine: EngineKind, t: &TableRef, change: PendingChange) -> Statement {
        let mut statements = build_statements(engine, t, &[change]).expect("valid change");
        assert_eq!(statements.len(), 1);
        statements.remove(0)
    }

    fn err(engine: EngineKind, change: PendingChange) -> EditError {
        build_statements(engine, &table(None, "t"), &[change]).expect_err("invalid change")
    }

    fn update_change() -> PendingChange {
        PendingChange::Update {
            key: pairs(&[("id", Cell::Int(7))]),
            set: pairs(&[("name", Cell::Text("Ada".into()))]),
            defaults: Vec::new(),
        }
    }

    #[test]
    fn postgres_update_uses_numbered_placeholders() {
        let s = one(PG, &table(None, "users"), update_change());

        assert_eq!(s.sql, r#"UPDATE "users" SET "name" = $1 WHERE "id" = $2"#);
        assert_eq!(s.params, vec![Cell::Text("Ada".into()), Cell::Int(7)]);
    }

    #[test]
    fn mysql_update_uses_question_mark_placeholders() {
        let s = one(MY, &table(None, "users"), update_change());

        assert_eq!(s.sql, "UPDATE `users` SET `name` = ? WHERE `id` = ?");
        assert_eq!(s.params, vec![Cell::Text("Ada".into()), Cell::Int(7)]);
    }

    #[test]
    fn postgres_insert_lists_columns_and_numbered_placeholders() {
        let change = PendingChange::Insert {
            values: pairs(&[
                ("a", Cell::Int(1)),
                ("b", Cell::Null),
                ("c", Cell::Bool(true)),
            ]),
        };

        let s = one(PG, &table(None, "t"), change);

        assert_eq!(
            s.sql,
            r#"INSERT INTO "t" ("a", "b", "c") VALUES ($1, $2, $3)"#
        );
        assert_eq!(s.params, vec![Cell::Int(1), Cell::Null, Cell::Bool(true)]);
    }

    #[test]
    fn mysql_insert_lists_columns_and_question_marks() {
        let change = PendingChange::Insert {
            values: pairs(&[("a", Cell::Int(1)), ("b", Cell::Int(2))]),
        };

        let s = one(MY, &table(None, "t"), change);

        assert_eq!(s.sql, "INSERT INTO `t` (`a`, `b`) VALUES (?, ?)");
        assert_eq!(s.params, vec![Cell::Int(1), Cell::Int(2)]);
    }

    #[test]
    fn postgres_delete_filters_by_key() {
        let change = PendingChange::Delete {
            key: pairs(&[("id", Cell::Int(3))]),
        };

        let s = one(PG, &table(None, "t"), change);

        assert_eq!(s.sql, r#"DELETE FROM "t" WHERE "id" = $1"#);
        assert_eq!(s.params, vec![Cell::Int(3)]);
    }

    #[test]
    fn mysql_delete_filters_by_key() {
        let change = PendingChange::Delete {
            key: pairs(&[("id", Cell::Int(3))]),
        };

        let s = one(MY, &table(None, "t"), change);

        assert_eq!(s.sql, "DELETE FROM `t` WHERE `id` = ?");
        assert_eq!(s.params, vec![Cell::Int(3)]);
    }

    #[test]
    fn postgres_schema_qualified_table_quotes_both_parts() {
        let s = one(PG, &table(Some("public"), "users"), update_change());

        assert!(s.sql.starts_with(r#"UPDATE "public"."users" SET"#));
    }

    #[test]
    fn mysql_schema_qualified_table_quotes_both_parts() {
        let s = one(MY, &table(Some("shop"), "users"), update_change());

        assert!(s.sql.starts_with("UPDATE `shop`.`users` SET"));
    }

    #[test]
    fn postgres_doubles_double_quotes_in_identifiers() {
        let change = PendingChange::Delete {
            key: pairs(&[(r#"we"ird"#, Cell::Int(1))]),
        };

        let s = one(PG, &table(Some(r#"s"x"#), r#"t"y"#), change);

        assert_eq!(s.sql, r#"DELETE FROM "s""x"."t""y" WHERE "we""ird" = $1"#);
    }

    #[test]
    fn mysql_doubles_backticks_in_identifiers() {
        let change = PendingChange::Delete {
            key: pairs(&[("we`ird", Cell::Int(1))]),
        };

        let s = one(MY, &table(Some("s`x"), "t`y"), change);

        assert_eq!(s.sql, "DELETE FROM `s``x`.`t``y` WHERE `we``ird` = ?");
    }

    #[test]
    fn mysql_leaves_double_quotes_in_identifiers_untouched() {
        let change = PendingChange::Delete {
            key: pairs(&[(r#"a"b"#, Cell::Int(1))]),
        };

        let s = one(MY, &table(None, "t"), change);

        assert_eq!(s.sql, r#"DELETE FROM `t` WHERE `a"b` = ?"#);
    }

    #[test]
    fn composite_key_is_joined_with_and_and_numbering_continues_after_set() {
        let change = PendingChange::Update {
            key: pairs(&[("a", Cell::Int(1)), ("b", Cell::Int(2))]),
            set: pairs(&[("x", Cell::Int(10)), ("y", Cell::Int(20))]),
            defaults: Vec::new(),
        };

        let s = one(PG, &table(None, "t"), change);

        assert_eq!(
            s.sql,
            r#"UPDATE "t" SET "x" = $1, "y" = $2 WHERE "a" = $3 AND "b" = $4"#
        );
        assert_eq!(
            s.params,
            vec![Cell::Int(10), Cell::Int(20), Cell::Int(1), Cell::Int(2)]
        );
    }

    #[test]
    fn mysql_composite_key_delete_is_joined_with_and() {
        let change = PendingChange::Delete {
            key: pairs(&[("a", Cell::Int(1)), ("b", Cell::Int(2))]),
        };

        let s = one(MY, &table(None, "t"), change);

        assert_eq!(s.sql, "DELETE FROM `t` WHERE `a` = ? AND `b` = ?");
    }

    #[test]
    fn values_never_appear_in_the_sql_text() {
        let change = PendingChange::Update {
            key: pairs(&[("id", Cell::Int(424242))]),
            set: pairs(&[("name", Cell::Text("Robert'); DROP TABLE x;--".into()))]),
            defaults: Vec::new(),
        };

        let s = one(PG, &table(None, "t"), change);

        assert!(!s.sql.contains("424242"));
        assert!(!s.sql.contains("DROP"));
    }

    #[test]
    fn placeholder_numbering_restarts_for_each_statement() {
        let changes = [
            update_change(),
            PendingChange::Delete {
                key: pairs(&[("id", Cell::Int(1))]),
            },
        ];

        let statements = build_statements(PG, &table(None, "t"), &changes).expect("valid");

        assert_eq!(statements[1].sql, r#"DELETE FROM "t" WHERE "id" = $1"#);
    }

    #[test]
    fn statements_keep_the_order_of_the_changes() {
        let changes = [
            PendingChange::Insert {
                values: pairs(&[("a", Cell::Int(1))]),
            },
            update_change(),
            PendingChange::Delete {
                key: pairs(&[("id", Cell::Int(1))]),
            },
        ];

        let statements = build_statements(MY, &table(None, "t"), &changes).expect("valid");

        let verbs: Vec<&str> = statements
            .iter()
            .filter_map(|s| s.sql.split(' ').next())
            .collect();
        assert_eq!(verbs, ["INSERT", "UPDATE", "DELETE"]);
    }

    #[test]
    fn no_changes_produce_no_statements() {
        let statements = build_statements(PG, &table(None, "t"), &[]).expect("valid");

        assert!(statements.is_empty());
    }

    #[test]
    fn columns_set_to_default_follow_the_values_in_both_engines() {
        let change = || PendingChange::Update {
            key: pairs(&[("id", Cell::Int(7))]),
            set: pairs(&[("name", Cell::Text("Ada".into()))]),
            defaults: vec!["created at".into()],
        };

        let postgres = one(PG, &table(None, "users"), change());
        let mysql = one(MY, &table(None, "users"), change());

        assert_eq!(
            postgres.sql,
            r#"UPDATE "users" SET "name" = $1, "created at" = DEFAULT WHERE "id" = $2"#
        );
        assert_eq!(
            mysql.sql,
            "UPDATE `users` SET `name` = ?, `created at` = DEFAULT WHERE `id` = ?"
        );
        assert_eq!(
            postgres.params,
            vec![Cell::Text("Ada".into()), Cell::Int(7)]
        );
    }

    #[test]
    fn an_update_of_defaults_only_has_no_value_parameters() {
        let change = PendingChange::Update {
            key: pairs(&[("id", Cell::Int(7))]),
            set: Vec::new(),
            defaults: vec!["status".into()],
        };

        let statement = one(PG, &table(None, "t"), change);

        assert_eq!(
            statement.sql,
            r#"UPDATE "t" SET "status" = DEFAULT WHERE "id" = $1"#
        );
        assert_eq!(statement.params, vec![Cell::Int(7)]);
    }

    #[test]
    fn update_without_key_is_missing_key() {
        let change = PendingChange::Update {
            key: vec![],
            set: pairs(&[("a", Cell::Int(1))]),
            defaults: Vec::new(),
        };

        assert_eq!(err(PG, change), EditError::MissingKey);
    }

    #[test]
    fn delete_without_key_is_missing_key() {
        let change = PendingChange::Delete { key: vec![] };

        assert_eq!(err(MY, change), EditError::MissingKey);
    }

    #[test]
    fn update_with_null_key_value_is_null_key() {
        let change = PendingChange::Update {
            key: pairs(&[("a", Cell::Int(1)), ("b", Cell::Null)]),
            set: pairs(&[("x", Cell::Int(1))]),
            defaults: Vec::new(),
        };

        assert_eq!(err(PG, change), EditError::NullKey { column: "b".into() });
    }

    #[test]
    fn delete_with_null_key_value_is_null_key() {
        let change = PendingChange::Delete {
            key: pairs(&[("id", Cell::Null)]),
        };

        assert_eq!(
            err(MY, change),
            EditError::NullKey {
                column: "id".into()
            }
        );
    }

    #[test]
    fn update_with_empty_set_is_empty_set() {
        let change = PendingChange::Update {
            key: pairs(&[("id", Cell::Int(1))]),
            set: vec![],
            defaults: Vec::new(),
        };

        assert_eq!(err(PG, change), EditError::EmptySet);
    }

    #[test]
    fn an_insert_with_no_values_inserts_a_row_of_defaults() {
        let t = table(Some("public"), "orders");
        let change = || PendingChange::Insert { values: vec![] };

        let postgres = one(PG, &t, change());
        let mysql = one(MY, &t, change());

        assert_eq!(
            postgres.sql,
            r#"INSERT INTO "public"."orders" DEFAULT VALUES"#
        );
        assert_eq!(mysql.sql, "INSERT INTO `public`.`orders` () VALUES ()");
        assert!(postgres.params.is_empty() && mysql.params.is_empty());
    }

    #[test]
    fn one_invalid_change_fails_the_whole_batch() {
        let changes = [update_change(), PendingChange::Delete { key: vec![] }];

        let result = build_statements(PG, &table(None, "t"), &changes);

        assert_eq!(result, Err(EditError::MissingKey));
    }

    #[test]
    fn errors_serialize_with_a_camel_case_kind() {
        let value = serde_json::to_value(EditError::NullKey {
            column: "id".into(),
        })
        .expect("EditError serializes");

        assert_eq!(
            value,
            serde_json::json!({ "kind": "nullKey", "column": "id" })
        );
    }
}
