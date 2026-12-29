use serde::Serialize;

use crate::dialects::engine_dialect;
use crate::domain::{EngineKind, ReferentialAction};
use crate::sql::check_fragment;

use super::dialect::{DdlDialect, referential_action};
use super::error::{DdlError, InvalidSchemaChange};
use super::piece::{Ddl, Touched, statements};
use super::types::{ColumnDef, SchemaChange};

/// One statement of a batch, with the changes (their indexes) it comes from: `change` to `last_change`. A
/// statement holds several changes where the engine joins a table's clauses into one `ALTER TABLE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DdlStatement {
    pub change: usize,
    pub last_change: usize,
    pub sql: String,
}

/// The DDL of `changes` to tables of `schema`, in order. Every change is checked before any SQL is
/// returned; an alter that changes nothing has no statement. Where DDL is not transactional (MySQL),
/// consecutive changes to one table are joined into one `ALTER TABLE` when they can be (see `piece`), so a
/// failure leaves none of them applied.
pub fn build_schema_changes(
    engine: EngineKind,
    schema: &str,
    changes: &[SchemaChange],
) -> Result<Vec<DdlStatement>, InvalidSchemaChange> {
    let dialect = engine_dialect(engine).ddl;
    let mut pieces = Vec::new();
    for (index, change) in changes.iter().enumerate() {
        let built = build_one(dialect, engine, schema, change)
            .map_err(|error| InvalidSchemaChange { index, error })?;
        // Checked like any other, but what runs depends on the table as it is then (see `rebuild`), so the
        // preview says what will happen instead.
        let built = if dialect.rebuilds_table(change) && !built.is_empty() {
            vec![Ddl::Statement(rebuild_note(dialect, change))]
        } else {
            built
        };
        pieces.extend(built.into_iter().map(|piece| (index, piece)));
    }
    Ok(statements(pieces, !dialect.transactional_ddl()))
}

fn build_one(
    dialect: &dyn DdlDialect,
    engine: EngineKind,
    schema: &str,
    change: &SchemaChange,
) -> Result<Vec<Ddl>, DdlError> {
    let table_sql = |table: &str| -> Result<String, DdlError> {
        Ok(format!(
            "{}.{}",
            dialect.quote(schema),
            dialect.quote(name(table)?)
        ))
    };
    let sql = match change {
        SchemaChange::CreateTable {
            table,
            columns,
            primary_key,
        } => {
            if columns.is_empty() {
                return Err(DdlError::NoColumns {
                    table: table.clone(),
                });
            }
            let mut lines = columns
                .iter()
                .map(|column| Ok(dialect.column_definition(valid_column(engine, column)?)))
                .collect::<Result<Vec<_>, DdlError>>()?;
            if !primary_key.is_empty() {
                lines.push(format!(
                    "PRIMARY KEY ({})",
                    column_list(dialect, primary_key)?
                ));
            }
            let table_sql = table_sql(table)?;
            let create = format!("CREATE TABLE {table_sql} (\n  {}\n)", lines.join(",\n  "));
            return Ok(std::iter::once(create)
                .chain(
                    columns
                        .iter()
                        .flat_map(|column| dialect.after_column_added(&table_sql, column)),
                )
                .map(Ddl::Statement)
                .collect());
        }
        SchemaChange::RenameTable { table, new_name } => {
            Ddl::Statement(dialect.rename_table(&table_sql(table)?, schema, name(new_name)?))
        }
        SchemaChange::DropTable { table } => {
            Ddl::Statement(format!("DROP TABLE {}", table_sql(table)?))
        }
        SchemaChange::SetTableComment { table, comment } => {
            dialect.table_comment(&table_sql(table)?, comment.as_deref())
        }
        SchemaChange::AddColumn { table, column } => {
            let table_sql = table_sql(table)?;
            let add = Ddl::clause(
                &table_sql,
                format!(
                    "ADD COLUMN {}",
                    dialect.column_definition(valid_column(engine, column)?)
                ),
                vec![Touched::column(&column.name)],
            );
            return Ok(std::iter::once(add)
                .chain(
                    dialect
                        .after_column_added(&table_sql, column)
                        .into_iter()
                        .map(Ddl::Statement),
                )
                .collect());
        }
        SchemaChange::RenameColumn {
            table,
            column,
            new_name,
        } => Ddl::clause(
            &table_sql(table)?,
            format!(
                "RENAME COLUMN {} TO {}",
                dialect.quote(name(column)?),
                dialect.quote(name(new_name)?)
            ),
            vec![Touched::column(column), Touched::column(new_name)],
        ),
        SchemaChange::DropColumn { table, column } => Ddl::clause(
            &table_sql(table)?,
            format!("DROP COLUMN {}", dialect.quote(name(column)?)),
            vec![Touched::column(column)],
        ),
        SchemaChange::AlterColumn {
            table,
            before,
            after,
        } => {
            if before.name != after.name {
                return Err(DdlError::RenameInAlter {
                    column: before.name.clone(),
                });
            }
            let after = valid_column(engine, after)?;
            return Ok(dialect.alter_column(&table_sql(table)?, before, after));
        }
        SchemaChange::AddForeignKey {
            table,
            name: key_name,
            columns,
            referenced_table,
            referenced_columns,
            on_update,
            on_delete,
        } => {
            let key_name = chosen_name(dialect, key_name.as_deref(), table, columns, "fkey")?;
            if columns.is_empty() || columns.len() != referenced_columns.len() {
                return Err(DdlError::ColumnsMismatch { name: key_name });
            }
            Ddl::clause(
                &table_sql(table)?,
                format!(
                    "ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({}){}{}",
                    dialect.quote(&key_name),
                    column_list(dialect, columns)?,
                    table_sql(referenced_table)?,
                    column_list(dialect, referenced_columns)?,
                    action_clause("ON UPDATE", *on_update),
                    action_clause("ON DELETE", *on_delete),
                ),
                vec![Touched::key(&key_name)],
            )
        }
        SchemaChange::DropForeignKey { table, name: key } => {
            dialect.drop_foreign_key(&table_sql(table)?, name(key)?)
        }
        SchemaChange::CreateIndex {
            table,
            name: index_name,
            columns,
            unique,
        } => {
            let suffix = if *unique { "key" } else { "idx" };
            let index_name = chosen_name(dialect, index_name.as_deref(), table, columns, suffix)?;
            if columns.is_empty() {
                return Err(DdlError::ColumnsMismatch { name: index_name });
            }
            dialect.create_index(
                &table_sql(table)?,
                &index_name,
                *unique,
                &column_list(dialect, columns)?,
            )
        }
        SchemaChange::DropIndex { table, name: index } => {
            dialect.drop_index(schema, &table_sql(table)?, name(index)?)
        }
    };
    Ok(vec![sql])
}

/// The preview of a change that recreates its table, as a SQL comment.
fn rebuild_note(dialect: &dyn DdlDialect, change: &SchemaChange) -> String {
    let (table, what) = match change {
        SchemaChange::AlterColumn { table, after, .. } => (
            table,
            format!("change column {}", dialect.quote(&after.name)),
        ),
        SchemaChange::AddForeignKey { table, columns, .. } => (
            table,
            format!("add a foreign key on {}", columns.join(", ")),
        ),
        SchemaChange::DropForeignKey { table, name } => {
            (table, format!("drop foreign key {}", dialect.quote(name)))
        }
        SchemaChange::DropColumn { table, column } => {
            (table, format!("drop column {}", dialect.quote(column)))
        }
        _ => return String::new(),
    };
    format!(
        "-- {what}: recreates {} and copies its rows, indexes and triggers",
        dialect.quote(table)
    )
}

/// `name`, refused when it is empty or only whitespace. Names are used as given otherwise (quoted).
fn name(name: &str) -> Result<&str, DdlError> {
    if name.trim().is_empty() {
        return Err(DdlError::EmptyName);
    }
    Ok(name)
}

/// `column` when its name, type, default and `ON UPDATE` can go into a statement.
fn valid_column(engine: EngineKind, column: &ColumnDef) -> Result<&ColumnDef, DdlError> {
    name(&column.name)?;
    if column.data_type.trim().is_empty() {
        return Err(DdlError::InvalidType {
            column: column.name.clone(),
            reason: "it is empty".to_owned(),
        });
    }
    check_fragment(engine, &column.data_type)
        .map_err(|issue| DdlError::invalid_type(&column.name, issue))?;
    for fragment in [&column.default, &column.on_update].into_iter().flatten() {
        check_fragment(engine, fragment)
            .map_err(|issue| DdlError::invalid_default(&column.name, issue))?;
    }
    Ok(column)
}

/// `"a", "b"`.
fn column_list(dialect: &dyn DdlDialect, columns: &[String]) -> Result<String, DdlError> {
    Ok(columns
        .iter()
        .map(|column| Ok(dialect.quote(name(column)?)))
        .collect::<Result<Vec<_>, DdlError>>()?
        .join(", "))
}

/// The name the user gave, or `<table>_<columns>_<suffix>` cut to the engine's identifier length.
fn chosen_name(
    dialect: &dyn DdlDialect,
    given: Option<&str>,
    table: &str,
    columns: &[String],
    suffix: &str,
) -> Result<String, DdlError> {
    if let Some(given) = given.filter(|given| !given.trim().is_empty()) {
        return Ok(given.to_owned());
    }
    let mut generated = format!("{}_{}_{suffix}", name(table)?, columns.join("_"));
    let mut end = dialect.max_identifier().min(generated.len());
    while !generated.is_char_boundary(end) {
        end -= 1;
    }
    generated.truncate(end);
    Ok(generated)
}

/// ` ON DELETE CASCADE`; nothing for `NO ACTION`, the default.
fn action_clause(keyword: &str, action: ReferentialAction) -> String {
    match action {
        ReferentialAction::NoAction => String::new(),
        action => format!(" {keyword} {}", referential_action(action)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PG: EngineKind = EngineKind::Postgres;
    const MY: EngineKind = EngineKind::MySql;

    fn column(name: &str, data_type: &str, nullable: bool, default: Option<&str>) -> ColumnDef {
        ColumnDef {
            name: name.into(),
            data_type: data_type.into(),
            nullable,
            default: default.map(Into::into),
            auto_increment: false,
            on_update: None,
            comment: None,
            collation: None,
        }
    }

    fn sql(engine: EngineKind, change: SchemaChange) -> Vec<String> {
        build_schema_changes(engine, "app", &[change])
            .unwrap()
            .into_iter()
            .map(|statement| statement.sql)
            .collect()
    }

    fn batch(engine: EngineKind, changes: &[SchemaChange]) -> Vec<(usize, usize, String)> {
        build_schema_changes(engine, "app", changes)
            .unwrap()
            .into_iter()
            .map(|statement| (statement.change, statement.last_change, statement.sql))
            .collect()
    }

    fn add(table: &str, name: &str) -> SchemaChange {
        SchemaChange::AddColumn {
            table: table.into(),
            column: column(name, "int", true, None),
        }
    }

    fn index(table: &str, name: &str, column: &str) -> SchemaChange {
        SchemaChange::CreateIndex {
            table: table.into(),
            name: Some(name.into()),
            columns: vec![column.into()],
            unique: false,
        }
    }

    #[test]
    fn mysql_joins_a_tables_consecutive_changes_into_one_alter() {
        let changes = [
            add("orders", "a"),
            index("orders", "orders_a_idx", "a"),
            SchemaChange::SetTableComment {
                table: "orders".into(),
                comment: Some("Orders".into()),
            },
            add("items", "b"),
            add("orders", "c"),
        ];

        assert_eq!(
            batch(MY, &changes),
            [
                (
                    0,
                    2,
                    "ALTER TABLE `app`.`orders` ADD COLUMN `a` int, ADD INDEX `orders_a_idx` (`a`), COMMENT = 'Orders'"
                        .to_owned()
                ),
                (3, 3, "ALTER TABLE `app`.`items` ADD COLUMN `b` int".to_owned()),
                (4, 4, "ALTER TABLE `app`.`orders` ADD COLUMN `c` int".to_owned()),
            ]
        );
    }

    #[test]
    fn mysql_starts_a_new_alter_when_a_change_touches_a_column_or_key_already_touched() {
        let changes = [
            SchemaChange::RenameColumn {
                table: "orders".into(),
                column: "a".into(),
                new_name: "B".into(),
            },
            SchemaChange::DropColumn {
                table: "orders".into(),
                column: "b".into(),
            },
            SchemaChange::DropForeignKey {
                table: "orders".into(),
                name: "fk".into(),
            },
            SchemaChange::DropIndex {
                table: "orders".into(),
                name: "fk".into(),
            },
        ];

        assert_eq!(
            batch(MY, &changes),
            [
                (
                    0,
                    0,
                    "ALTER TABLE `app`.`orders` RENAME COLUMN `a` TO `B`".to_owned()
                ),
                (
                    1,
                    2,
                    "ALTER TABLE `app`.`orders` DROP COLUMN `b`, DROP FOREIGN KEY `fk`".to_owned()
                ),
                (
                    3,
                    3,
                    "ALTER TABLE `app`.`orders` DROP INDEX `fk`".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn mysql_keeps_statements_that_are_not_alters_apart() {
        let changes = [
            add("orders", "a"),
            SchemaChange::DropTable {
                table: "old".into(),
            },
            add("orders", "b"),
        ];

        assert_eq!(
            batch(MY, &changes)
                .into_iter()
                .map(|(first, last, _)| (first, last))
                .collect::<Vec<_>>(),
            [(0, 0), (1, 1), (2, 2)]
        );
    }

    #[test]
    fn postgres_keeps_one_statement_per_change() {
        let changes = [add("orders", "a"), add("orders", "b")];

        assert_eq!(
            batch(PG, &changes),
            [
                (
                    0,
                    0,
                    r#"ALTER TABLE "app"."orders" ADD COLUMN "a" int"#.to_owned()
                ),
                (
                    1,
                    1,
                    r#"ALTER TABLE "app"."orders" ADD COLUMN "b" int"#.to_owned()
                ),
            ]
        );
    }

    #[test]
    fn create_table_quotes_names_and_keeps_types_and_defaults() {
        let change = SchemaChange::CreateTable {
            table: "or\"ders".into(),
            columns: vec![
                column("id", "bigint", false, None),
                column("status", "varchar(20)", true, Some("'new'")),
            ],
            primary_key: vec!["id".into()],
        };

        assert_eq!(
            sql(PG, change),
            [
                "CREATE TABLE \"app\".\"or\"\"ders\" (\n  \"id\" bigint NOT NULL,\n  \"status\" varchar(20) DEFAULT 'new',\n  PRIMARY KEY (\"id\")\n)"
            ]
        );
    }

    #[test]
    fn alter_column_is_one_statement_per_engine_and_none_when_nothing_changes() {
        let before = column("total", "integer", true, None);
        let after = column("total", "numeric(10,2)", false, Some("0"));
        let alter = |before: &ColumnDef, after: &ColumnDef| SchemaChange::AlterColumn {
            table: "orders".into(),
            before: before.clone(),
            after: after.clone(),
        };

        assert_eq!(
            sql(PG, alter(&before, &after)),
            [
                "ALTER TABLE \"app\".\"orders\" ALTER COLUMN \"total\" TYPE numeric(10,2) USING \"total\"::numeric(10,2), ALTER COLUMN \"total\" SET NOT NULL, ALTER COLUMN \"total\" SET DEFAULT 0"
            ]
        );
        assert_eq!(
            sql(MY, alter(&before, &after)),
            ["ALTER TABLE `app`.`orders` MODIFY COLUMN `total` numeric(10,2) NOT NULL DEFAULT 0"]
        );
        assert!(sql(PG, alter(&before, &before)).is_empty());
    }

    #[test]
    fn an_auto_increment_column_is_an_identity_in_postgres() {
        let id = ColumnDef {
            auto_increment: true,
            ..column("id", "bigint", false, None)
        };
        let change = SchemaChange::CreateTable {
            table: "tags".into(),
            columns: vec![id.clone()],
            primary_key: vec!["id".into()],
        };

        assert_eq!(
            sql(PG, change.clone()),
            [
                "CREATE TABLE \"app\".\"tags\" (\n  \"id\" bigint NOT NULL GENERATED BY DEFAULT AS IDENTITY,\n  PRIMARY KEY (\"id\")\n)"
            ]
        );
        assert_eq!(
            sql(MY, change),
            [
                "CREATE TABLE `app`.`tags` (\n  `id` bigint NOT NULL AUTO_INCREMENT,\n  PRIMARY KEY (`id`)\n)"
            ]
        );
        let plain = column("id", "bigint", false, None);
        let alter = |before: &ColumnDef, after: &ColumnDef| SchemaChange::AlterColumn {
            table: "tags".into(),
            before: before.clone(),
            after: after.clone(),
        };
        assert_eq!(
            sql(PG, alter(&plain, &id)),
            [
                "ALTER TABLE \"app\".\"tags\" ALTER COLUMN \"id\" ADD GENERATED BY DEFAULT AS IDENTITY"
            ]
        );
        assert_eq!(
            sql(PG, alter(&id, &plain)),
            ["ALTER TABLE \"app\".\"tags\" ALTER COLUMN \"id\" DROP IDENTITY IF EXISTS"]
        );
    }

    #[test]
    fn a_new_type_keeps_the_collation_while_the_type_takes_one() {
        let code = ColumnDef {
            collation: Some("C".into()),
            ..column("code", "varchar(40)", false, None)
        };
        let alter = |after: ColumnDef| SchemaChange::AlterColumn {
            table: "items".into(),
            before: code.clone(),
            after,
        };
        let wider = ColumnDef {
            data_type: "varchar(80)".into(),
            ..code.clone()
        };
        let number = ColumnDef {
            data_type: "integer".into(),
            ..code.clone()
        };

        assert_eq!(
            sql(PG, alter(wider.clone())),
            [
                "ALTER TABLE \"app\".\"items\" ALTER COLUMN \"code\" TYPE varchar(80) COLLATE \"C\" USING \"code\"::varchar(80)"
            ]
        );
        assert_eq!(
            sql(PG, alter(number.clone())),
            [
                "ALTER TABLE \"app\".\"items\" ALTER COLUMN \"code\" TYPE integer USING \"code\"::integer"
            ]
        );
        let mysql_code = ColumnDef {
            collation: Some("utf8mb4_bin".into()),
            ..wider
        };
        assert_eq!(
            sql(MY, alter(mysql_code)),
            [
                "ALTER TABLE `app`.`items` MODIFY COLUMN `code` varchar(80) COLLATE `utf8mb4_bin` NOT NULL"
            ]
        );
        assert_eq!(
            sql(MY, alter(number)),
            ["ALTER TABLE `app`.`items` MODIFY COLUMN `code` integer NOT NULL"]
        );
    }

    #[test]
    fn comments_go_in_the_definition_in_mysql_and_in_comment_on_in_postgres() {
        let note = ColumnDef {
            comment: Some("Customer's note".into()),
            ..column("note", "text", true, None)
        };
        let add = SchemaChange::AddColumn {
            table: "orders".into(),
            column: note.clone(),
        };
        assert_eq!(
            sql(PG, add.clone()),
            [
                "ALTER TABLE \"app\".\"orders\" ADD COLUMN \"note\" text",
                "COMMENT ON COLUMN \"app\".\"orders\".\"note\" IS 'Customer''s note'",
            ]
        );
        assert_eq!(
            sql(MY, add),
            ["ALTER TABLE `app`.`orders` ADD COLUMN `note` text COMMENT 'Customer''s note'"]
        );

        let uncommented = SchemaChange::AlterColumn {
            table: "orders".into(),
            before: note.clone(),
            after: ColumnDef {
                comment: None,
                ..note
            },
        };
        assert_eq!(
            sql(PG, uncommented),
            ["COMMENT ON COLUMN \"app\".\"orders\".\"note\" IS NULL"]
        );

        let table = |comment: Option<&str>| SchemaChange::SetTableComment {
            table: "orders".into(),
            comment: comment.map(Into::into),
        };
        assert_eq!(
            sql(PG, table(Some("Orders"))),
            ["COMMENT ON TABLE \"app\".\"orders\" IS 'Orders'"]
        );
        assert_eq!(
            sql(PG, table(None)),
            ["COMMENT ON TABLE \"app\".\"orders\" IS NULL"]
        );
        assert_eq!(
            sql(MY, table(Some("Orders"))),
            ["ALTER TABLE `app`.`orders` COMMENT = 'Orders'"]
        );
        assert_eq!(
            sql(MY, table(None)),
            ["ALTER TABLE `app`.`orders` COMMENT = ''"]
        );
    }

    #[test]
    fn foreign_keys_and_indexes_get_default_names_and_engine_drops() {
        let key = SchemaChange::AddForeignKey {
            table: "orders".into(),
            name: None,
            columns: vec!["user_id".into()],
            referenced_table: "users".into(),
            referenced_columns: vec!["id".into()],
            on_update: ReferentialAction::NoAction,
            on_delete: ReferentialAction::Cascade,
        };
        assert_eq!(
            sql(MY, key),
            [
                "ALTER TABLE `app`.`orders` ADD CONSTRAINT `orders_user_id_fkey` FOREIGN KEY (`user_id`) REFERENCES `app`.`users` (`id`) ON DELETE CASCADE"
            ]
        );
        let drop_key = SchemaChange::DropForeignKey {
            table: "orders".into(),
            name: "k".into(),
        };
        assert_eq!(
            sql(MY, drop_key),
            ["ALTER TABLE `app`.`orders` DROP FOREIGN KEY `k`"]
        );
        let index = SchemaChange::CreateIndex {
            table: "orders".into(),
            name: None,
            columns: vec!["code".into()],
            unique: true,
        };
        assert_eq!(
            sql(PG, index.clone()),
            ["CREATE UNIQUE INDEX \"orders_code_key\" ON \"app\".\"orders\" (\"code\")"]
        );
        assert_eq!(
            sql(MY, index),
            ["ALTER TABLE `app`.`orders` ADD UNIQUE INDEX `orders_code_key` (`code`)"]
        );
        let drop_index = |engine| {
            sql(
                engine,
                SchemaChange::DropIndex {
                    table: "orders".into(),
                    name: "i".into(),
                },
            )
        };
        assert_eq!(drop_index(PG), ["DROP INDEX \"app\".\"i\""]);
        assert_eq!(
            drop_index(MY),
            ["ALTER TABLE `app`.`orders` DROP INDEX `i`"]
        );
    }

    #[test]
    fn a_type_or_default_that_could_end_or_comment_out_the_statement_is_refused() {
        for (data_type, default) in [
            ("int; DROP TABLE x", None),
            ("int -- x", None),
            ("int", Some("1); DROP TABLE x; --")),
            ("int", Some("'open")),
        ] {
            let change = SchemaChange::AddColumn {
                table: "t".into(),
                column: column("c", data_type, true, default),
            };
            let error = build_schema_changes(PG, "app", &[change]).unwrap_err();
            assert!(
                matches!(
                    error.error,
                    DdlError::InvalidType { .. } | DdlError::InvalidDefault { .. }
                ),
                "{data_type} {default:?}: {error:?}"
            );
        }
    }

    #[test]
    fn empty_names_and_unpaired_key_columns_are_refused_with_their_index() {
        let changes = [
            SchemaChange::DropTable { table: "ok".into() },
            SchemaChange::RenameTable {
                table: "t".into(),
                new_name: " ".into(),
            },
        ];
        assert_eq!(
            build_schema_changes(PG, "app", &changes).unwrap_err(),
            InvalidSchemaChange {
                index: 1,
                error: DdlError::EmptyName
            }
        );
    }
}
