//! The catalog rows `table_structure` reads, as plain Rust values, and the pure steps that turn them into
//! domain types: MySQL's spellings of defaults, actions and timings, grouping per-column rows into indexes
//! and foreign keys, and the trigger part of the DDL. Unit tested without a server.

use crate::domain::{
    ColumnIdentity, ForeignKey, GeneratedColumn, ReferentialAction, TableIndex, TableTrigger,
    TriggerEvent, TriggerTiming,
};

use super::sql::quote_identifier;

/// One row of `COLUMNS_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ColumnRow {
    pub name: String,
    pub column_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub extra: String,
    pub generation_expression: String,
    pub comment: String,
    pub data_type: String,
    /// `COLLATION_NAME`: set for text columns only.
    pub collation: Option<String>,
}

/// One row of `INDEXES_SQL` (one key part).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IndexPartRow {
    pub index: String,
    pub column: Option<String>,
    pub expression: Option<String>,
    pub non_unique: bool,
    pub index_type: String,
    pub collation: Option<String>,
    pub sub_part: Option<i64>,
}

/// One row of `FOREIGN_KEYS_SQL` / `REFERENCED_BY_SQL` (one column pair).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ForeignKeyPartRow {
    pub name: String,
    pub schema: String,
    pub table: String,
    pub column: String,
    pub referenced_schema: String,
    pub referenced_table: String,
    pub referenced_column: String,
    pub update_rule: String,
    pub delete_rule: String,
}

/// One row of `TRIGGERS_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TriggerRow {
    pub name: String,
    pub timing: String,
    pub event: String,
    pub orientation: String,
    pub statement: String,
}

/// Types whose default `information_schema` prints as a bare number.
const NUMERIC_TYPES: [&str; 12] = [
    "tinyint",
    "smallint",
    "mediumint",
    "int",
    "integer",
    "bigint",
    "decimal",
    "numeric",
    "float",
    "double",
    "real",
    "year",
];

/// The default as SQL. `information_schema` gives literals unquoted (`new` for `DEFAULT 'new'`) and
/// expressions as written (`CURRENT_TIMESTAMP`, marked `DEFAULT_GENERATED` in `EXTRA`), so a literal of a
/// non-numeric type is quoted back; bit and hex literals (`b'1'`, `0x0A`) are already SQL.
pub(super) fn column_default(raw: Option<&str>, data_type: &str, extra: &str) -> Option<String> {
    let raw = raw?;
    if extra.contains("DEFAULT_GENERATED") {
        return Some(raw.to_owned());
    }
    let numeric = NUMERIC_TYPES.contains(&data_type.to_ascii_lowercase().as_str());
    if numeric || raw.starts_with("b'") || raw.starts_with("0x") {
        return Some(raw.to_owned());
    }
    Some(format!("'{}'", raw.replace('\'', "''")))
}

/// MariaDB's `COLUMN_DEFAULT` is already SQL (`'new'`, `0`, `current_timestamp()`), and the text `NULL` stands
/// for a nullable column with no default, so only that one is dropped.
pub(super) fn mariadb_column_default(raw: Option<&str>) -> Option<String> {
    raw.filter(|raw| !raw.eq_ignore_ascii_case("null"))
        .map(str::to_owned)
}

pub(super) fn identity(extra: &str) -> Option<ColumnIdentity> {
    extra
        .to_ascii_lowercase()
        .contains("auto_increment")
        .then_some(ColumnIdentity::AutoIncrement)
}

/// The expression after `on update` in `EXTRA` (`DEFAULT_GENERATED on update CURRENT_TIMESTAMP(3)`), as
/// MySQL writes it.
pub(super) fn on_update(extra: &str) -> Option<String> {
    let mut words = extra.split_whitespace();
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("on") {
            let mut rest = words.clone();
            if rest
                .next()
                .is_some_and(|next| next.eq_ignore_ascii_case("update"))
            {
                return rest.next().map(str::to_owned);
            }
        }
    }
    None
}

/// `information_schema` escapes the quotes inside a generation expression (`_utf8mb4\'x\'`); they are
/// unescaped so the expression reads as SQL again.
pub(super) fn generated(extra: &str, expression: &str) -> Option<GeneratedColumn> {
    let stored = if extra.contains("STORED GENERATED") {
        true
    } else if extra.contains("VIRTUAL GENERATED") {
        false
    } else {
        return None;
    };
    Some(GeneratedColumn {
        expression: expression.replace("\\'", "'"),
        stored,
    })
}

pub(super) fn referential_action(rule: &str) -> ReferentialAction {
    match rule {
        "CASCADE" => ReferentialAction::Cascade,
        "SET NULL" => ReferentialAction::SetNull,
        "SET DEFAULT" => ReferentialAction::SetDefault,
        "RESTRICT" => ReferentialAction::Restrict,
        _ => ReferentialAction::NoAction,
    }
}

/// `None` for a timing or event MySQL does not have (it only has these).
fn trigger_timing(timing: &str) -> Option<TriggerTiming> {
    match timing {
        "BEFORE" => Some(TriggerTiming::Before),
        "AFTER" => Some(TriggerTiming::After),
        _ => None,
    }
}

fn trigger_event(event: &str) -> Option<TriggerEvent> {
    match event {
        "INSERT" => Some(TriggerEvent::Insert),
        "UPDATE" => Some(TriggerEvent::Update),
        "DELETE" => Some(TriggerEvent::Delete),
        _ => None,
    }
}

/// Triggers with a `CREATE TRIGGER` statement rebuilt for each (MySQL has no `SHOW CREATE TABLE` part for
/// them). Rows with a timing or event this code does not know are skipped rather than mislabeled.
pub(super) fn triggers(table: &str, rows: Vec<TriggerRow>) -> Vec<TableTrigger> {
    rows.into_iter()
        .filter_map(|row| {
            let timing = trigger_timing(&row.timing)?;
            let event = trigger_event(&row.event)?;
            let definition = format!(
                "CREATE TRIGGER {} {} {} ON {} FOR EACH {} {}",
                quote_identifier(&row.name),
                timing.sql(),
                event.sql(),
                quote_identifier(table),
                row.orientation,
                row.statement
            );
            Some(TableTrigger {
                name: row.name,
                timing,
                events: vec![event],
                for_each_row: row.orientation == "ROW",
                definition,
            })
        })
        .collect()
}

/// The `SHOW CREATE` output followed by the triggers. A trigger body with `;` inside (`BEGIN ... END`) is
/// wrapped in `DELIMITER ;;`, as `mysqldump` does, so the script still splits into the right statements.
pub(super) fn ddl_with_triggers(create: &str, triggers: &[TableTrigger]) -> String {
    let mut statements = vec![format!("{};", create.trim_end().trim_end_matches(';'))];
    statements.extend(triggers.iter().map(|trigger| {
        if trigger.definition.contains(';') {
            format!("DELIMITER ;;\n{};;\nDELIMITER ;", trigger.definition)
        } else {
            format!("{};", trigger.definition)
        }
    }));
    statements.join("\n\n")
}

/// Groups key parts (already in index and key order) into indexes. A key part shows its column, its
/// prefix length (`name(10)`), or its expression, and ` DESC` when descending.
pub(super) fn group_indexes(rows: Vec<IndexPartRow>) -> Vec<TableIndex> {
    let mut indexes: Vec<TableIndex> = Vec::new();
    for row in rows {
        let mut part = match (row.column, row.expression) {
            (Some(column), _) => column,
            (None, Some(expression)) => expression,
            (None, None) => String::new(),
        };
        if let Some(length) = row.sub_part {
            part = format!("{part}({length})");
        }
        if row.collation.as_deref() == Some("D") {
            part.push_str(" DESC");
        }
        if let Some(last) = indexes.last_mut().filter(|index| index.name == row.index) {
            last.columns.push(part);
            continue;
        }
        indexes.push(TableIndex {
            primary: row.index == "PRIMARY",
            name: row.index,
            columns: vec![part],
            unique: !row.non_unique,
            method: row.index_type,
            predicate: None,
        });
    }
    indexes
}

/// Groups column pairs (already ordered by table, constraint and position) into foreign keys.
pub(super) fn group_foreign_keys(rows: Vec<ForeignKeyPartRow>) -> Vec<ForeignKey> {
    let mut keys: Vec<ForeignKey> = Vec::new();
    for row in rows {
        let same_key = |key: &&mut ForeignKey| {
            key.name == row.name && key.schema == row.schema && key.table == row.table
        };
        if let Some(last) = keys.last_mut().filter(same_key) {
            last.columns.push(row.column);
            last.referenced_columns.push(row.referenced_column);
            continue;
        }
        keys.push(ForeignKey {
            name: row.name,
            schema: row.schema,
            table: row.table,
            columns: vec![row.column],
            referenced_schema: row.referenced_schema,
            referenced_table: row.referenced_table,
            referenced_columns: vec![row.referenced_column],
            on_update: referential_action(&row.update_rule),
            on_delete: referential_action(&row.delete_rule),
        });
    }
    keys
}

/// `information_schema` uses empty strings for "no comment".
pub(super) fn non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(index: &str, column: &str) -> IndexPartRow {
        IndexPartRow {
            index: index.into(),
            column: Some(column.into()),
            expression: None,
            non_unique: false,
            index_type: "BTREE".into(),
            collation: Some("A".into()),
            sub_part: None,
        }
    }

    fn fk_part(name: &str, column: &str, referenced: &str) -> ForeignKeyPartRow {
        ForeignKeyPartRow {
            name: name.into(),
            schema: "app".into(),
            table: "lines".into(),
            column: column.into(),
            referenced_schema: "app".into(),
            referenced_table: "orders".into(),
            referenced_column: referenced.into(),
            update_rule: "NO ACTION".into(),
            delete_rule: "CASCADE".into(),
        }
    }

    #[test]
    fn mariadb_defaults_are_sql_already_and_the_text_null_is_no_default() {
        assert_eq!(mariadb_column_default(Some("'new'")), Some("'new'".into()));
        assert_eq!(
            mariadb_column_default(Some("current_timestamp()")),
            Some("current_timestamp()".into())
        );
        assert_eq!(mariadb_column_default(Some("NULL")), None);
        assert_eq!(mariadb_column_default(None), None);
    }

    #[test]
    fn literal_defaults_are_quoted_unless_numeric() {
        assert_eq!(
            column_default(Some("new"), "varchar", ""),
            Some("'new'".into())
        );
        assert_eq!(
            column_default(Some("it's"), "text", ""),
            Some("'it''s'".into())
        );
        assert_eq!(column_default(Some("1"), "int", ""), Some("1".into()));
        assert_eq!(column_default(Some("b'1'"), "bit", ""), Some("b'1'".into()));
        assert_eq!(column_default(None, "varchar", ""), None);
    }

    #[test]
    fn expression_defaults_are_kept_as_written() {
        assert_eq!(
            column_default(Some("CURRENT_TIMESTAMP"), "timestamp", "DEFAULT_GENERATED"),
            Some("CURRENT_TIMESTAMP".into())
        );
    }

    #[test]
    fn auto_increment_is_an_identity() {
        assert_eq!(
            identity("auto_increment"),
            Some(ColumnIdentity::AutoIncrement)
        );
        assert_eq!(identity("DEFAULT_GENERATED"), None);
    }

    #[test]
    fn on_update_is_the_expression_after_on_update_in_extra() {
        assert_eq!(
            on_update("DEFAULT_GENERATED on update CURRENT_TIMESTAMP(3)").as_deref(),
            Some("CURRENT_TIMESTAMP(3)")
        );
        assert_eq!(
            on_update("on update CURRENT_TIMESTAMP").as_deref(),
            Some("CURRENT_TIMESTAMP")
        );
        assert_eq!(on_update("auto_increment"), None);
        assert_eq!(on_update(""), None);
    }

    #[test]
    fn generated_columns_unescape_their_quotes() {
        assert_eq!(
            generated("VIRTUAL GENERATED", r"concat(`code`,_utf8mb4\' x\')"),
            Some(GeneratedColumn {
                expression: "concat(`code`,_utf8mb4' x')".into(),
                stored: false,
            })
        );
        assert_eq!(
            generated("STORED GENERATED", "(`a` * 2)").map(|column| column.stored),
            Some(true)
        );
        assert_eq!(generated("", ""), None);
    }

    #[test]
    fn rules_map_to_referential_actions() {
        let actions: Vec<_> = [
            "NO ACTION",
            "RESTRICT",
            "CASCADE",
            "SET NULL",
            "SET DEFAULT",
        ]
        .into_iter()
        .map(referential_action)
        .collect();

        assert_eq!(
            actions,
            [
                ReferentialAction::NoAction,
                ReferentialAction::Restrict,
                ReferentialAction::Cascade,
                ReferentialAction::SetNull,
                ReferentialAction::SetDefault,
            ]
        );
    }

    #[test]
    fn key_parts_group_into_indexes_in_key_order() {
        let mut desc = part("created_idx", "created_at");
        desc.collation = Some("D".into());
        desc.non_unique = true;
        let mut functional = part("lower_idx", "");
        functional.column = None;
        functional.expression = Some("lower(`status`)".into());
        let mut prefix = part("name_idx", "name");
        prefix.sub_part = Some(10);

        let indexes = group_indexes(vec![
            desc,
            functional,
            prefix,
            part("PRIMARY", "tenant_id"),
            part("PRIMARY", "id"),
        ]);

        let summary: Vec<_> = indexes
            .iter()
            .map(|index| {
                (
                    index.name.as_str(),
                    index.columns.clone(),
                    index.unique,
                    index.primary,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "created_idx",
                    vec!["created_at DESC".to_owned()],
                    false,
                    false
                ),
                ("lower_idx", vec!["lower(`status`)".to_owned()], true, false),
                ("name_idx", vec!["name(10)".to_owned()], true, false),
                (
                    "PRIMARY",
                    vec!["tenant_id".to_owned(), "id".to_owned()],
                    true,
                    true
                ),
            ]
        );
    }

    #[test]
    fn column_pairs_group_into_composite_foreign_keys() {
        let keys = group_foreign_keys(vec![
            fk_part("lines_order_fk", "tenant_id", "tenant_id"),
            fk_part("lines_order_fk", "order_id", "id"),
            fk_part("lines_tenant_fk", "tenant_id", "id"),
        ]);

        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].columns, ["tenant_id", "order_id"]);
        assert_eq!(keys[0].referenced_columns, ["tenant_id", "id"]);
        assert_eq!(keys[0].on_delete, ReferentialAction::Cascade);
    }

    #[test]
    fn triggers_get_a_create_statement() {
        let rows = vec![TriggerRow {
            name: "touch".into(),
            timing: "BEFORE".into(),
            event: "INSERT".into(),
            orientation: "ROW".into(),
            statement: "SET NEW.status = 'open'".into(),
        }];

        let triggers = triggers("orders", rows);

        assert_eq!(
            triggers[0].definition,
            "CREATE TRIGGER `touch` BEFORE INSERT ON `orders` FOR EACH ROW SET NEW.status = 'open'"
        );
        assert_eq!(triggers[0].events, [TriggerEvent::Insert]);
        assert!(triggers[0].for_each_row);
    }

    #[test]
    fn trigger_bodies_with_semicolons_are_wrapped_in_a_delimiter() {
        let rows = vec![
            TriggerRow {
                name: "a".into(),
                timing: "AFTER".into(),
                event: "DELETE".into(),
                orientation: "ROW".into(),
                statement: "BEGIN SET @n = 1; END".into(),
            },
            TriggerRow {
                name: "b".into(),
                timing: "BEFORE".into(),
                event: "UPDATE".into(),
                orientation: "ROW".into(),
                statement: "SET @n = 2".into(),
            },
        ];

        let script = ddl_with_triggers("CREATE TABLE `t` (`id` int)", &triggers("t", rows));

        assert_eq!(
            script,
            "CREATE TABLE `t` (`id` int);\n\n\
             DELIMITER ;;\nCREATE TRIGGER `a` AFTER DELETE ON `t` FOR EACH ROW BEGIN SET @n = 1; END;;\nDELIMITER ;\n\n\
             CREATE TRIGGER `b` BEFORE UPDATE ON `t` FOR EACH ROW SET @n = 2;"
        );
    }
}
