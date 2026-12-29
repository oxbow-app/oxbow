//! A new definition turned into the statements that apply it. Pure: nothing is sent here.

use crate::domain::{EngineKind, SchemaObjectRef};
use crate::sql::split_statements;

use super::dialect::DefinitionDialect;
use super::error::DefinitionRefusal;
use super::target::creates;

/// One statement of the new definition and the script line it starts on (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PlannedStatement {
    pub sql: String,
    pub first_line: u32,
}

/// What applying a definition runs, in order: the drop (if the engine needs one), then the script's
/// statements, inside one transaction when the engine allows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DefinitionPlan {
    pub drop: Option<String>,
    pub statements: Vec<PlannedStatement>,
    pub transactional: bool,
}

impl DefinitionPlan {
    /// Every statement it runs, `BEGIN` and `COMMIT` included, for Preview SQL.
    pub fn preview(&self) -> Vec<String> {
        let body = self.drop.iter().cloned().chain(
            self.statements
                .iter()
                .map(|statement| statement.sql.clone()),
        );
        if !self.transactional {
            return body.collect();
        }
        std::iter::once("BEGIN".to_owned())
            .chain(body)
            .chain(std::iter::once("COMMIT".to_owned()))
            .collect()
    }
}

/// The plan for replacing `object` of `schema` with `script`. The script's first statement must create the
/// object itself; the ones after it (a `COMMENT ON`) run as they are.
pub(super) fn plan_definition(
    dialect: &dyn DefinitionDialect,
    engine: EngineKind,
    schema: &str,
    object: &SchemaObjectRef,
    script: &str,
) -> Result<DefinitionPlan, DefinitionRefusal> {
    if !dialect.edits(object.kind) {
        return Err(DefinitionRefusal::NotEditable);
    }
    let statements: Vec<PlannedStatement> = split_statements(engine, script)
        .iter()
        .map(|span| PlannedStatement {
            sql: span.text(script).to_owned(),
            first_line: line_at(script, span.start),
        })
        .collect();
    let Some(first) = statements.first() else {
        return Err(DefinitionRefusal::Empty);
    };
    if !creates(engine, &first.sql, schema, object) {
        return Err(DefinitionRefusal::OtherObject);
    }
    Ok(DefinitionPlan {
        drop: dialect.drop_statement(schema, object),
        statements,
        transactional: dialect.transactional(),
    })
}

/// The 1-based line of byte `offset` of `script`.
fn line_at(script: &str, offset: usize) -> u32 {
    let before = script.get(..offset).unwrap_or(script);
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialects::engine_dialect;
    use crate::domain::SchemaObjectKind;

    fn object(kind: SchemaObjectKind, name: &str, table: Option<&str>) -> SchemaObjectRef {
        SchemaObjectRef {
            kind,
            name: name.into(),
            signature: None,
            table: table.map(Into::into),
        }
    }

    fn plan(
        engine: EngineKind,
        schema: &str,
        object: &SchemaObjectRef,
        script: &str,
    ) -> Result<DefinitionPlan, DefinitionRefusal> {
        plan_definition(
            engine_dialect(engine).definitions,
            engine,
            schema,
            object,
            script,
        )
    }

    #[test]
    fn a_postgres_function_is_replaced_in_place_within_a_transaction() {
        let script = "CREATE OR REPLACE FUNCTION public.f() RETURNS int AS $$ select 1; $$ LANGUAGE sql;\n\n\
                      COMMENT ON FUNCTION public.f() IS 'one';";
        let plan = plan(
            EngineKind::Postgres,
            "public",
            &object(SchemaObjectKind::Function, "f", None),
            script,
        )
        .unwrap();

        assert_eq!(plan.drop, None);
        assert_eq!(plan.statements.len(), 2);
        assert_eq!(plan.statements[1].first_line, 3);
        assert_eq!(plan.preview().first().map(String::as_str), Some("BEGIN"));
        assert_eq!(plan.preview().last().map(String::as_str), Some("COMMIT"));
    }

    #[test]
    fn a_postgres_trigger_is_dropped_from_its_table_first() {
        let plan = plan(
            EngineKind::Postgres,
            "app",
            &object(SchemaObjectKind::Trigger, "touch", Some("orders")),
            "CREATE TRIGGER touch BEFORE UPDATE ON app.orders FOR EACH ROW EXECUTE FUNCTION app.touch();",
        )
        .unwrap();

        assert_eq!(
            plan.drop.as_deref(),
            Some(r#"DROP TRIGGER "touch" ON "app"."orders""#)
        );
    }

    #[test]
    fn a_mysql_procedure_is_dropped_and_created_without_a_transaction() {
        let script = "DELIMITER ;;\nCREATE PROCEDURE `add`(IN a INT)\nBEGIN\n  SELECT a;\nEND;;\nDELIMITER ;";
        let plan = plan(
            EngineKind::MySql,
            "app",
            &object(SchemaObjectKind::Procedure, "add", None),
            script,
        )
        .unwrap();

        assert_eq!(
            plan.drop.as_deref(),
            Some("DROP PROCEDURE IF EXISTS `app`.`add`")
        );
        assert!(!plan.transactional);
        assert_eq!(plan.statements.len(), 1);
        assert_eq!(plan.statements[0].first_line, 2);
        assert!(plan.statements[0].sql.ends_with("END"));
    }

    #[test]
    fn sqlite_edits_triggers_but_has_no_routines() {
        let trigger = plan(
            EngineKind::Sqlite,
            "main",
            &object(SchemaObjectKind::Trigger, "audit", Some("t")),
            "CREATE TRIGGER audit AFTER INSERT ON t BEGIN SELECT 1; END;",
        )
        .unwrap();

        assert_eq!(
            trigger.drop.as_deref(),
            Some(r#"DROP TRIGGER "main"."audit""#)
        );
        assert!(trigger.transactional);
        assert_eq!(
            plan(
                EngineKind::Sqlite,
                "main",
                &object(SchemaObjectKind::Function, "f", None),
                "CREATE FUNCTION f()",
            ),
            Err(DefinitionRefusal::NotEditable)
        );
    }

    #[test]
    fn an_empty_script_or_another_object_is_refused() {
        let function = object(SchemaObjectKind::Function, "f", None);

        assert_eq!(
            plan(EngineKind::Postgres, "public", &function, "  -- nothing\n"),
            Err(DefinitionRefusal::Empty)
        );
        assert_eq!(
            plan(
                EngineKind::Postgres,
                "public",
                &function,
                "CREATE FUNCTION public.g() RETURNS int AS 'select 1' LANGUAGE sql"
            ),
            Err(DefinitionRefusal::OtherObject)
        );
    }

    #[test]
    fn sequences_types_and_events_are_not_edited() {
        assert_eq!(
            plan(
                EngineKind::MySql,
                "app",
                &object(SchemaObjectKind::Event, "nightly", None),
                "CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY DO SELECT 1",
            ),
            Err(DefinitionRefusal::NotEditable)
        );
    }
}
