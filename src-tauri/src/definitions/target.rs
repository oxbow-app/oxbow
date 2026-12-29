//! Whether a statement creates a given object: the kind keyword after `CREATE`, then the object's name,
//! bare or after its schema. A lexical check, through the splitter's tokens, so names in strings or comments
//! do not count. It keeps a tab tied to one object from dropping it to create another one.

use crate::domain::{EngineKind, SchemaObjectKind, SchemaObjectRef};
use crate::sql::named_words;

/// Words that may sit between the kind keyword and the name.
const IF_NOT_EXISTS: [&str; 3] = ["if", "not", "exists"];

pub(super) fn creates(
    engine: EngineKind,
    statement: &str,
    schema: &str,
    object: &SchemaObjectRef,
) -> bool {
    let Some(keyword) = keyword(object.kind) else {
        return false;
    };
    let words = named_words(engine, statement);
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    if !first.eq_ignore_ascii_case("create") {
        return false;
    }
    let Some(at) = rest
        .iter()
        .position(|word| word.eq_ignore_ascii_case(keyword))
    else {
        return false;
    };
    let mut names = rest[at + 1..].iter().skip_while(|word| {
        IF_NOT_EXISTS
            .iter()
            .any(|skip| word.eq_ignore_ascii_case(skip))
    });
    let same =
        |word: Option<&&str>| word.is_some_and(|word| word.eq_ignore_ascii_case(&object.name));
    let first_name = names.next();
    if same(first_name) {
        return true;
    }
    first_name.is_some_and(|word| word.eq_ignore_ascii_case(schema)) && same(names.next())
}

fn keyword(kind: SchemaObjectKind) -> Option<&'static str> {
    match kind {
        SchemaObjectKind::Function => Some("function"),
        SchemaObjectKind::Procedure => Some("procedure"),
        SchemaObjectKind::Trigger => Some("trigger"),
        SchemaObjectKind::Sequence | SchemaObjectKind::Enum | SchemaObjectKind::Event => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(kind: SchemaObjectKind, name: &str) -> SchemaObjectRef {
        SchemaObjectRef {
            kind,
            name: name.into(),
            signature: None,
            table: None,
        }
    }

    #[test]
    fn a_qualified_postgres_function_is_found_after_its_schema() {
        let sql = "CREATE OR REPLACE FUNCTION public.add_one(n integer) RETURNS integer AS $$ select 1 $$";

        assert!(creates(
            EngineKind::Postgres,
            sql,
            "public",
            &object(SchemaObjectKind::Function, "add_one")
        ));
    }

    #[test]
    fn a_mysql_definer_does_not_hide_the_name() {
        let sql = "CREATE DEFINER=`root`@`%` PROCEDURE `add`(IN a INT) BEGIN SELECT a; END";

        assert!(creates(
            EngineKind::MySql,
            sql,
            "app",
            &object(SchemaObjectKind::Procedure, "add")
        ));
    }

    #[test]
    fn another_name_or_kind_is_another_object() {
        let sql = "CREATE TRIGGER other AFTER INSERT ON t BEGIN SELECT 1; END";
        let trigger = object(SchemaObjectKind::Trigger, "audit");

        assert!(!creates(EngineKind::Sqlite, sql, "main", &trigger));
        assert!(!creates(
            EngineKind::Sqlite,
            "CREATE VIEW audit AS SELECT 1",
            "main",
            &trigger
        ));
        assert!(!creates(
            EngineKind::Sqlite,
            "DROP TRIGGER audit",
            "main",
            &trigger
        ));
    }

    #[test]
    fn if_not_exists_and_quoted_names_are_read_through() {
        let sql = "CREATE TRIGGER IF NOT EXISTS \"Audit\" AFTER INSERT ON t BEGIN SELECT 1; END";

        assert!(creates(
            EngineKind::Sqlite,
            sql,
            "main",
            &object(SchemaObjectKind::Trigger, "Audit")
        ));
    }
}
