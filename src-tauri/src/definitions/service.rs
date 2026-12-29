//! Replacing the definition of a function, procedure or trigger with one the user edited.
//!
//! The change runs on a connection of its own beside the window's session: the editor may have a transaction
//! open, which a `BEGIN` / `COMMIT` here must not join or end, and on MySQL the connection opens in the
//! object's database so the unqualified names of `SHOW CREATE` land there. Where DDL is transactional
//! (PostgreSQL, SQLite) the drop and the new definition commit together or not at all. MySQL commits each DDL
//! statement, so when the new definition fails after the drop, the old one, read just before, is created again.

use crate::dialects::engine_dialect;
use crate::domain::{DriverError, EngineKind, SchemaObjectRef, StatementFailure};
use crate::drivers::Session;
use crate::sessions::SessionPool;
use crate::sql::split_statements;

use super::error::{DefinitionError, DefinitionOutcome};
use super::plan::{DefinitionPlan, plan_definition};

pub struct DefinitionService<'a> {
    pool: &'a SessionPool,
}

impl<'a> DefinitionService<'a> {
    pub fn new(pool: &'a SessionPool) -> Self {
        Self { pool }
    }

    /// Every statement `apply` would run for `script`, `BEGIN` and `COMMIT` included. Nothing is sent.
    pub fn preview(
        &self,
        session_id: &str,
        schema: &str,
        object: &SchemaObjectRef,
        script: &str,
    ) -> Result<Vec<String>, DefinitionError> {
        let engine = self.pool.engine(session_id)?;
        let dialect = engine_dialect(engine).definitions;
        Ok(plan_definition(dialect, engine, schema, object, script)?.preview())
    }

    /// Replaces `object`'s definition with `script`. A read-only connection refuses before anything is built.
    pub async fn apply(
        &self,
        session_id: &str,
        schema: &str,
        object: &SchemaObjectRef,
        script: &str,
    ) -> Result<(), DefinitionError> {
        let engine = self.pool.engine(session_id)?;
        if self.pool.is_read_only(session_id)? {
            return Err(DefinitionError::ReadOnly);
        }
        let dialect = engine_dialect(engine).definitions;
        // Checked before connecting, so a refused script costs no connection.
        plan_definition(dialect, engine, schema, object, script)?;
        let side = self
            .pool
            .connect_like(session_id, dialect.database_for(schema).as_deref())
            .await?;
        replace_definition(&*side.session, engine, schema, object, script).await
    }
}

/// Replaces `object` of `schema` with the one `script` creates, on `session`, which must be in the database
/// [`DefinitionService::apply`] opens for it and run nothing else meanwhile.
pub async fn replace_definition(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    object: &SchemaObjectRef,
    script: &str,
) -> Result<(), DefinitionError> {
    let plan = plan_definition(
        engine_dialect(engine).definitions,
        engine,
        schema,
        object,
        script,
    )?;
    let target = Target {
        engine,
        schema,
        object,
    };
    apply_plan(session, &target, &plan).await
}

/// The object a plan replaces, and the engine it lives in.
pub(super) struct Target<'a> {
    pub engine: EngineKind,
    pub schema: &'a str,
    pub object: &'a SchemaObjectRef,
}

pub(super) async fn apply_plan(
    session: &dyn Session,
    target: &Target<'_>,
    plan: &DefinitionPlan,
) -> Result<(), DefinitionError> {
    if plan.transactional {
        return apply_in_transaction(session, plan).await;
    }
    apply_with_restore(session, target, plan).await
}

async fn apply_in_transaction(
    session: &dyn Session,
    plan: &DefinitionPlan,
) -> Result<(), DefinitionError> {
    run(session, "BEGIN").await?;
    if let Err(failure) = run_plan(session, plan).await {
        rollback(session).await;
        return Err(failure.into_error(DefinitionOutcome::Unchanged));
    }
    if let Err(error) = run(session, "COMMIT").await {
        rollback(session).await;
        return Err(error.into());
    }
    Ok(())
}

/// MySQL: the old definition is read first, so it can be created again if the new one fails after the drop.
/// The drop is `IF EXISTS`, so the definition of an object a failed Apply left dropped can be applied again.
async fn apply_with_restore(
    session: &dyn Session,
    target: &Target<'_>,
    plan: &DefinitionPlan,
) -> Result<(), DefinitionError> {
    // An object a failed Apply already dropped has no definition to read; applying it again only creates it.
    let original = match session
        .object_definition(target.schema, target.object)
        .await
    {
        Ok(original) => Some(original),
        Err(error) => {
            log::warn!("the definition to restore on failure could not be read: {error}");
            None
        }
    };
    if let Some(drop) = &plan.drop {
        run(session, drop).await?;
    }
    let Err(failure) = run_statements(session, plan).await else {
        return Ok(());
    };
    if failure.statement > 0 {
        return Err(failure.into_error(DefinitionOutcome::Partial));
    }
    let Some(original) = original else {
        return Err(failure.into_error(DefinitionOutcome::Dropped));
    };
    let outcome = match restore(session, target.engine, &original).await {
        Ok(()) => DefinitionOutcome::Restored,
        Err(error) => {
            log::error!("recreating the old definition after a failed one failed: {error}");
            DefinitionOutcome::Dropped
        }
    };
    Err(failure.into_error(outcome))
}

async fn restore(
    session: &dyn Session,
    engine: EngineKind,
    original: &str,
) -> Result<(), StatementFailure> {
    for span in split_statements(engine, original) {
        session.execute_located(span.text(original)).await?;
    }
    Ok(())
}

/// A statement of the new definition the server rejected: which one (counting from 0) and on which line of
/// the script.
struct PlanFailure {
    statement: usize,
    line: Option<u32>,
    error: DriverError,
}

impl PlanFailure {
    fn into_error(self, outcome: DefinitionOutcome) -> DefinitionError {
        DefinitionError::Failed {
            line: self.line,
            outcome,
            source: self.error,
        }
    }
}

/// The drop, then the new definition's statements.
async fn run_plan(session: &dyn Session, plan: &DefinitionPlan) -> Result<(), PlanFailure> {
    if let Some(drop) = &plan.drop {
        run(session, drop).await.map_err(|error| PlanFailure {
            statement: 0,
            line: None,
            error,
        })?;
    }
    run_statements(session, plan).await
}

async fn run_statements(session: &dyn Session, plan: &DefinitionPlan) -> Result<(), PlanFailure> {
    for (index, statement) in plan.statements.iter().enumerate() {
        session
            .execute_located(&statement.sql)
            .await
            .map_err(|failure| PlanFailure {
                statement: index,
                line: failure
                    .line
                    .map(|line| statement.first_line.saturating_add(line - 1)),
                error: failure.error,
            })?;
    }
    Ok(())
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session
        .execute_located(sql)
        .await
        .map_err(|failure| failure.error)
}

/// The original error is what the user needs to see, so a failed rollback is only logged.
async fn rollback(session: &dyn Session) {
    if let Err(error) = run(session, "ROLLBACK").await {
        log::error!("ROLLBACK after a failed definition failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::plan::PlannedStatement;
    use crate::domain::SchemaObjectKind;
    use crate::drivers::fake::FakeSession;

    fn function() -> SchemaObjectRef {
        SchemaObjectRef {
            kind: SchemaObjectKind::Function,
            name: "add_one".into(),
            signature: None,
            table: None,
        }
    }

    fn plan(transactional: bool, drop: Option<&str>, statements: &[(&str, u32)]) -> DefinitionPlan {
        DefinitionPlan {
            drop: drop.map(Into::into),
            statements: statements
                .iter()
                .map(|(sql, first_line)| PlannedStatement {
                    sql: (*sql).into(),
                    first_line: *first_line,
                })
                .collect(),
            transactional,
        }
    }

    async fn apply(
        session: &FakeSession,
        engine: EngineKind,
        plan: &DefinitionPlan,
    ) -> Result<(), DefinitionError> {
        let object = function();
        let target = Target {
            engine,
            schema: "public",
            object: &object,
        };
        apply_plan(session, &target, plan).await
    }

    #[tokio::test]
    async fn a_transactional_engine_commits_the_drop_and_the_definition_together() {
        let session = FakeSession::with_rows(0, 1);

        apply(
            &session,
            EngineKind::Sqlite,
            &plan(true, Some("DROP x"), &[("CREATE x", 1)]),
        )
        .await
        .unwrap();

        assert_eq!(
            session.executed(),
            ["BEGIN", "DROP x", "CREATE x", "COMMIT"]
        );
    }

    #[tokio::test]
    async fn a_failure_rolls_back_and_reports_the_script_line() {
        let session = FakeSession::with_rows(0, 1).failing_on("COMMENT");

        let error = apply(
            &session,
            EngineKind::Postgres,
            &plan(true, None, &[("CREATE x", 1), ("COMMENT ON x", 7)]),
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error,
            DefinitionError::Failed {
                line: Some(7),
                outcome: DefinitionOutcome::Unchanged,
                ..
            }
        ));
        assert_eq!(
            session.executed().last().map(String::as_str),
            Some("ROLLBACK")
        );
    }

    #[tokio::test]
    async fn mysql_creates_the_old_definition_again_when_the_new_one_fails() {
        let session = FakeSession::with_rows(0, 1).failing_on("broken");

        let error = apply(
            &session,
            EngineKind::MySql,
            &plan(false, Some("DROP FUNCTION f"), &[("CREATE broken", 2)]),
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error,
            DefinitionError::Failed {
                line: Some(2),
                outcome: DefinitionOutcome::Restored,
                ..
            }
        ));
        let executed = session.executed();
        assert_eq!(executed[0], "DROP FUNCTION f");
        assert!(executed[2].starts_with("CREATE FUNCTION public.add_one"));
        assert!(!executed.iter().any(|sql| sql == "BEGIN"));
    }

    #[tokio::test]
    async fn mysql_says_the_object_is_gone_when_the_old_definition_fails_too() {
        let session = FakeSession::with_rows(0, 1).failing_on("CREATE");

        let error = apply(
            &session,
            EngineKind::MySql,
            &plan(false, Some("DROP FUNCTION f"), &[("CREATE broken", 1)]),
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error,
            DefinitionError::Failed {
                outcome: DefinitionOutcome::Dropped,
                ..
            }
        ));
    }
}
