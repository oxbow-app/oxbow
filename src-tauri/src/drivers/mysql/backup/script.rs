//! The SQL text a MySQL backup is made of, built from catalog values. Pure: unit tested without a server.

use crate::domain::BackupTable;

use super::super::structure::quote_identifier;

/// One column of a table or view, from `information_schema.COLUMNS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ColumnRow {
    pub name: String,
    /// `DATA_TYPE`: `int`, `varchar`, `blob`, `point`.
    pub data_type: String,
    /// `EXTRA`: `auto_increment`, `STORED GENERATED`, `DEFAULT_GENERATED`.
    pub extra: String,
}

/// Types whose values are bytes, not text in a character set: written as hex so the file stays UTF-8 and
/// no byte is reinterpreted. Spatial values are their internal bytes (SRID and WKB), which the server takes
/// back as they are.
const BINARY_TYPES: [&str; 15] = [
    "binary",
    "varbinary",
    "tinyblob",
    "blob",
    "mediumblob",
    "longblob",
    "bit",
    "geometry",
    "point",
    "linestring",
    "polygon",
    "multipoint",
    "multilinestring",
    "multipolygon",
    "geometrycollection",
];

/// Types written as bare numbers.
const NUMERIC_TYPES: [&str; 10] = [
    "tinyint",
    "smallint",
    "mediumint",
    "int",
    "bigint",
    "decimal",
    "double",
    "year",
    "integer",
    "numeric",
];

/// How a table's rows are read and written back; `None` when it has no column to insert.
pub(super) fn table_rows(table: &str, columns: &[ColumnRow]) -> Option<BackupTable> {
    let stored: Vec<&ColumnRow> = columns
        .iter()
        .filter(|column| !is_generated(&column.extra))
        .collect();
    if stored.is_empty() {
        return None;
    }
    let literals: Vec<String> = stored.iter().map(|column| literal(column)).collect();
    let names: Vec<String> = stored
        .iter()
        .map(|column| quote_identifier(&column.name))
        .collect();
    let quoted = quote_identifier(table);
    Some(BackupTable {
        name: table.to_owned(),
        select: format!("SELECT {} FROM {quoted}", literals.join(", ")),
        insert: format!("INSERT INTO {quoted} ({}) VALUES", names.join(", ")),
    })
}

/// A computed column (`VIRTUAL GENERATED`, `STORED GENERATED`, and MariaDB's older `VIRTUAL` and
/// `PERSISTENT`): the server fills it. `DEFAULT_GENERATED` is not one: it marks an expression default.
fn is_generated(extra: &str) -> bool {
    let extra = extra.to_ascii_uppercase();
    extra.contains("VIRTUAL GENERATED")
        || extra.contains("STORED GENERATED")
        || matches!(extra.as_str(), "VIRTUAL" | "PERSISTENT" | "STORED")
}

/// The expression that gives a column's value as an SQL literal, written by the server.
fn literal(column: &ColumnRow) -> String {
    let name = quote_identifier(&column.name);
    let data_type = column.data_type.to_ascii_lowercase();
    if BINARY_TYPES.contains(&data_type.as_str()) || data_type == "geomcollection" {
        return format!(
            "IF({name} IS NULL, 'NULL', IF(LENGTH({name}) = 0, '''''', CONCAT('0x', HEX({name}))))"
        );
    }
    if data_type == "float" {
        // A `float` prints with about six digits; as a `double` it prints every digit of the stored value,
        // which reads back as the same `float`.
        return format!("IFNULL(CAST({name} * 1E0 AS CHAR), 'NULL')");
    }
    if NUMERIC_TYPES.contains(&data_type.as_str()) {
        return format!("IFNULL(CAST({name} AS CHAR), 'NULL')");
    }
    format!("QUOTE({name})")
}

/// A stand-in for a view, with its column names: views may read each other in any order, so each exists as
/// this first and gets its real definition once every table, routine and stand-in is there (`mysqldump`
/// does the same).
pub(super) fn view_stand_in(view: &str, columns: &[ColumnRow]) -> String {
    let columns: Vec<String> = columns
        .iter()
        .map(|column| format!("1 AS {}", quote_identifier(&column.name)))
        .collect();
    format!(
        "CREATE VIEW {} AS SELECT {}",
        quote_identifier(view),
        columns.join(", ")
    )
}

/// `SHOW CREATE VIEW` turned into the statement that replaces the stand-in.
pub(super) fn view_definition(create: &str) -> String {
    let create = without_definer(create.trim_end().trim_end_matches(';'));
    match create.strip_prefix("CREATE ") {
        Some(rest) => format!("CREATE OR REPLACE {rest}"),
        None => create,
    }
}

/// A `SHOW CREATE` statement without its `DEFINER=user@host` clause, so the object belongs to whoever
/// restores it: naming another account needs a privilege few users have, and the account may not exist on
/// the server the backup is restored to.
pub(super) fn without_definer(create: &str) -> String {
    let Some(start) = definer_start(create) else {
        return create.to_owned();
    };
    let after_keyword = start + "DEFINER=".len();
    let Some(user_end) = account_part_end(create, after_keyword) else {
        return create.to_owned();
    };
    let mut end = user_end;
    if create[end..].starts_with('@') {
        let Some(host_end) = account_part_end(create, end + 1) else {
            return create.to_owned();
        };
        end = host_end;
    }
    let rest = create[end..].trim_start();
    format!("{}{rest}", &create[..start])
}

/// Where `DEFINER=` starts, when it sits in the statement's head: right after `CREATE`, or after the
/// `ALGORITHM=` of a view. Anywhere else it is part of a body.
fn definer_start(create: &str) -> Option<usize> {
    let head = create.strip_prefix("CREATE ")?;
    let mut offset = "CREATE ".len();
    let mut rest = head;
    if rest.starts_with("ALGORITHM=") {
        let word = rest.find(' ')? + 1;
        offset += word;
        rest = &rest[word..];
    }
    rest.starts_with("DEFINER=").then_some(offset)
}

/// The end of the user or host starting at `start`: a quoted name (`` ` `` doubled inside), or a bare one up
/// to the `@` or the space.
fn account_part_end(text: &str, start: usize) -> Option<usize> {
    let rest = text.get(start..)?;
    let Some(quote) = rest
        .chars()
        .next()
        .filter(|c| matches!(c, '`' | '\'' | '"'))
    else {
        return Some(start + rest.find(['@', ' ']).unwrap_or(rest.len()));
    };
    let mut characters = rest.char_indices().skip(1).peekable();
    while let Some((index, character)) = characters.next() {
        if character != quote {
            continue;
        }
        if characters.peek().is_some_and(|(_, next)| *next == quote) {
            characters.next();
            continue;
        }
        return Some(start + index + 1);
    }
    None
}

/// `'text'` as a MySQL string literal.
pub(super) fn quote_text(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, data_type: &str, extra: &str) -> ColumnRow {
        ColumnRow {
            name: name.into(),
            data_type: data_type.into(),
            extra: extra.into(),
        }
    }

    #[test]
    fn each_kind_of_column_is_read_as_a_literal_the_server_writes() {
        let table = table_rows(
            "t",
            &[
                column("id", "int", "auto_increment"),
                column("name", "varchar", ""),
                column("photo", "blob", ""),
                column("ratio", "float", ""),
            ],
        )
        .unwrap();

        assert_eq!(
            table.select,
            "SELECT IFNULL(CAST(`id` AS CHAR), 'NULL'), QUOTE(`name`), \
             IF(`photo` IS NULL, 'NULL', IF(LENGTH(`photo`) = 0, '''''', CONCAT('0x', HEX(`photo`)))), \
             IFNULL(CAST(`ratio` * 1E0 AS CHAR), 'NULL') FROM `t`"
        );
        assert_eq!(
            table.insert,
            "INSERT INTO `t` (`id`, `name`, `photo`, `ratio`) VALUES"
        );
    }

    #[test]
    fn generated_columns_are_left_to_the_server() {
        let table = table_rows(
            "t",
            &[
                column("a", "int", ""),
                column("double_a", "int", "STORED GENERATED"),
                column("made", "timestamp", "DEFAULT_GENERATED"),
            ],
        )
        .unwrap();

        assert_eq!(table.insert, "INSERT INTO `t` (`a`, `made`) VALUES");
    }

    #[test]
    fn a_table_of_generated_columns_only_has_no_rows_to_write() {
        assert_eq!(
            table_rows("t", &[column("a", "int", "VIRTUAL GENERATED")]),
            None
        );
    }

    #[test]
    fn a_view_stands_in_with_its_column_names() {
        let sql = view_stand_in(
            "v",
            &[column("a", "int", ""), column("odd`name", "int", "")],
        );

        assert_eq!(sql, "CREATE VIEW `v` AS SELECT 1 AS `a`, 1 AS `odd``name`");
    }

    #[test]
    fn a_view_definition_replaces_the_stand_in_without_its_definer() {
        let sql = view_definition(
            "CREATE ALGORITHM=UNDEFINED DEFINER=`root`@`%` SQL SECURITY DEFINER VIEW `v` AS select 1 AS `a`",
        );

        assert_eq!(
            sql,
            "CREATE OR REPLACE ALGORITHM=UNDEFINED SQL SECURITY DEFINER VIEW `v` AS select 1 AS `a`"
        );
    }

    #[test]
    fn the_definer_is_dropped_from_routines_and_triggers() {
        assert_eq!(
            without_definer("CREATE DEFINER=`app`@`localhost` FUNCTION `f`() RETURNS int RETURN 1"),
            "CREATE FUNCTION `f`() RETURNS int RETURN 1"
        );
        assert_eq!(
            without_definer(
                "CREATE DEFINER=`odd``user`@`10.0.0.%` TRIGGER `t` BEFORE INSERT ON `a` FOR EACH ROW SET @x = 1"
            ),
            "CREATE TRIGGER `t` BEFORE INSERT ON `a` FOR EACH ROW SET @x = 1"
        );
    }

    #[test]
    fn a_definer_inside_a_body_stays() {
        let create = "CREATE FUNCTION `f`() RETURNS text RETURN 'DEFINER=`x`@`y` '";

        assert_eq!(without_definer(create), create);
    }

    #[test]
    fn text_is_quoted_for_mysql() {
        assert_eq!(quote_text("it's a \\ path"), "'it''s a \\\\ path'");
    }
}
