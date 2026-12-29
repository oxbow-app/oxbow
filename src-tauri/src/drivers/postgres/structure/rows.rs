//! The catalog rows `table_structure` reads, as plain Rust values, and the decoding of PostgreSQL's
//! one-letter catalog codes. Pure: no I/O, so it is unit tested without a server.

use crate::domain::{
    ColumnIdentity, GeneratedColumn, ReferentialAction, TableKind, TriggerEvent, TriggerTiming,
};

/// One row of `RELATION_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RelationRow {
    pub oid: u32,
    pub relkind: String,
    pub comment: Option<String>,
    /// `schema.name`, each part quoted by `quote_ident`.
    pub qualified_name: String,
    pub persistence: String,
    pub partition_key: Option<String>,
    pub view_definition: Option<String>,
}

/// One row of `COLUMNS_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ColumnRow {
    pub name: String,
    pub quoted_name: String,
    pub data_type: String,
    pub nullable: bool,
    /// `attidentity`: `a`, `d` or empty.
    pub identity: String,
    /// `attgenerated`: `s` or empty.
    pub generated: String,
    /// The default, or the generation expression when `generated` is set.
    pub expression: Option<String>,
    pub comment: Option<String>,
    /// A collation the column declares, quoted.
    pub collation: Option<String>,
}

/// The name `quote_ident` wrote: without the surrounding quotes and with `""` back to `"`.
pub(super) fn unquote_identifier(quoted: &str) -> String {
    quoted
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .map_or_else(|| quoted.to_owned(), |inner| inner.replace("\"\"", "\""))
}

/// One row of `CONSTRAINTS_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ConstraintRow {
    pub name: String,
    pub quoted_name: String,
    /// `contype`: `p`, `u`, `f`, `c` or `x`.
    pub kind: String,
    pub definition: String,
    /// The condition of a check constraint.
    pub expression: Option<String>,
    pub columns: Vec<String>,
    pub referenced_schema: Option<String>,
    pub referenced_table: Option<String>,
    pub referenced_columns: Vec<String>,
    pub on_update: String,
    pub on_delete: String,
}

/// One row of `REFERENCED_BY_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IncomingKeyRow {
    pub name: String,
    pub schema: String,
    pub table: String,
    pub columns: Vec<String>,
    pub referenced_columns: Vec<String>,
    pub on_update: String,
    pub on_delete: String,
}

/// One row of `INDEXES_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IndexRow {
    pub name: String,
    pub method: String,
    pub unique: bool,
    pub primary: bool,
    pub columns: Vec<String>,
    pub predicate: Option<String>,
    pub definition: String,
    /// The index implements a primary key, unique or exclusion constraint, whose definition already
    /// creates it.
    pub backs_constraint: bool,
}

/// One row of `TRIGGERS_SQL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TriggerRow {
    pub name: String,
    pub tgtype: i32,
    pub definition: String,
}

/// `relkind` as the domain kind. Only the kinds `RELATION_SQL` selects reach here.
pub(super) fn relation_kind(relkind: &str) -> TableKind {
    match relkind {
        "v" => TableKind::View,
        "m" => TableKind::MaterializedView,
        _ => TableKind::Table,
    }
}

pub(super) fn identity(code: &str) -> Option<ColumnIdentity> {
    match code {
        "a" => Some(ColumnIdentity::Always),
        "d" => Some(ColumnIdentity::ByDefault),
        _ => None,
    }
}

/// The generation expression of a generated column, `None` for a plain one. PostgreSQL 17 only has
/// stored generated columns (`s`); a virtual (`v`, PostgreSQL 18) is reported as not stored.
pub(super) fn generated(code: &str, expression: Option<&str>) -> Option<GeneratedColumn> {
    let stored = match code {
        "s" => true,
        "v" => false,
        _ => return None,
    };
    Some(GeneratedColumn {
        expression: expression.unwrap_or_default().to_owned(),
        stored,
    })
}

/// `confupdtype` / `confdeltype`.
pub(super) fn referential_action(code: &str) -> ReferentialAction {
    match code {
        "r" => ReferentialAction::Restrict,
        "c" => ReferentialAction::Cascade,
        "n" => ReferentialAction::SetNull,
        "d" => ReferentialAction::SetDefault,
        _ => ReferentialAction::NoAction,
    }
}

// `tgtype` bits, from PostgreSQL's `catalog/pg_trigger.h`.
const TRIGGER_TYPE_ROW: i32 = 1 << 0;
const TRIGGER_TYPE_BEFORE: i32 = 1 << 1;
const TRIGGER_TYPE_INSERT: i32 = 1 << 2;
const TRIGGER_TYPE_DELETE: i32 = 1 << 3;
const TRIGGER_TYPE_UPDATE: i32 = 1 << 4;
const TRIGGER_TYPE_TRUNCATE: i32 = 1 << 5;
const TRIGGER_TYPE_INSTEAD: i32 = 1 << 6;

pub(super) fn trigger_timing(tgtype: i32) -> TriggerTiming {
    if tgtype & TRIGGER_TYPE_INSTEAD != 0 {
        return TriggerTiming::InsteadOf;
    }
    if tgtype & TRIGGER_TYPE_BEFORE != 0 {
        return TriggerTiming::Before;
    }
    TriggerTiming::After
}

pub(super) fn trigger_events(tgtype: i32) -> Vec<TriggerEvent> {
    [
        (TRIGGER_TYPE_INSERT, TriggerEvent::Insert),
        (TRIGGER_TYPE_UPDATE, TriggerEvent::Update),
        (TRIGGER_TYPE_DELETE, TriggerEvent::Delete),
        (TRIGGER_TYPE_TRUNCATE, TriggerEvent::Truncate),
    ]
    .into_iter()
    .filter(|(bit, _)| tgtype & bit != 0)
    .map(|(_, event)| event)
    .collect()
}

pub(super) fn trigger_for_each_row(tgtype: i32) -> bool {
    tgtype & TRIGGER_TYPE_ROW != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquoting_gives_back_the_name_quote_ident_wrote() {
        assert_eq!(unquote_identifier(r#""C""#), "C");
        assert_eq!(unquote_identifier("ucs_basic"), "ucs_basic");
        assert_eq!(unquote_identifier(r#""a""b""#), r#"a"b"#);
    }

    #[test]
    fn a_before_insert_or_update_row_trigger_decodes_its_type_bits() {
        // `CREATE TRIGGER ... BEFORE INSERT OR UPDATE ... FOR EACH ROW` is stored as 23.
        assert_eq!(trigger_timing(23), TriggerTiming::Before);
        assert_eq!(
            trigger_events(23),
            [TriggerEvent::Insert, TriggerEvent::Update]
        );
        assert!(trigger_for_each_row(23));
    }

    #[test]
    fn an_after_statement_trigger_has_no_row_or_before_bit() {
        let tgtype = TRIGGER_TYPE_DELETE | TRIGGER_TYPE_TRUNCATE;

        assert_eq!(trigger_timing(tgtype), TriggerTiming::After);
        assert_eq!(
            trigger_events(tgtype),
            [TriggerEvent::Delete, TriggerEvent::Truncate]
        );
        assert!(!trigger_for_each_row(tgtype));
    }

    #[test]
    fn instead_of_wins_over_the_other_timings() {
        let tgtype = TRIGGER_TYPE_ROW | TRIGGER_TYPE_INSTEAD | TRIGGER_TYPE_INSERT;

        assert_eq!(trigger_timing(tgtype), TriggerTiming::InsteadOf);
    }

    #[test]
    fn referential_actions_decode_every_code() {
        let decoded: Vec<_> = ["a", "r", "c", "n", "d"]
            .into_iter()
            .map(referential_action)
            .collect();

        assert_eq!(
            decoded,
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
    fn identity_codes_map_to_always_and_by_default() {
        assert_eq!(identity("a"), Some(ColumnIdentity::Always));
        assert_eq!(identity("d"), Some(ColumnIdentity::ByDefault));
        assert_eq!(identity(""), None);
    }

    #[test]
    fn a_stored_generated_column_keeps_its_expression() {
        assert_eq!(
            generated("s", Some("price * quantity")),
            Some(GeneratedColumn {
                expression: "price * quantity".into(),
                stored: true,
            })
        );
        assert_eq!(generated("", Some("now()")), None);
    }

    #[test]
    fn relkinds_map_to_tables_views_and_materialized_views() {
        assert_eq!(relation_kind("r"), TableKind::Table);
        assert_eq!(relation_kind("p"), TableKind::Table);
        assert_eq!(relation_kind("v"), TableKind::View);
        assert_eq!(relation_kind("m"), TableKind::MaterializedView);
    }
}
