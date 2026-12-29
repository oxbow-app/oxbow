use super::rebuild::apply_with_rebuilds;
use crate::ddl::{
    DdlStatement, InvalidSchemaChange, SchemaChange, build_schema_changes, transactional_ddl,
};
use crate::dialects::engine_dialect;
use crate::domain::{ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};

/// Why a batch of schema changes was not applied, or not all of it.
#[derive(Debug, thiserror::Error)]
pub enum ApplySchemaChangesError {
    /// A change could not be turned into DDL. Nothing was sent to the server.
    #[error(transparent)]
    InvalidChange(#[from] InvalidSchemaChange),
    /// The server rejected the statement of changes `index` to `last` (counting from 0; the same change
    /// unless the engine joined several into one `ALTER TABLE`). The first `applied` changes stay applied:
    /// none when the engine's DDL is transactional (everything was rolled back), every change before
    /// `index` otherwise.
    #[error("schema change {index} failed: {source}")]
    ChangeFailed {
        index: usize,
        last: usize,
        applied: usize,
        #[source]
        source: DriverError,
    },
    /// `BEGIN` or `COMMIT` failed; nothing was applied.
    #[error("the transaction failed: {source}")]
    Transaction {
        #[source]
        source: DriverError,
    },
}

/// The DDL `apply_schema_changes` would run for `changes` to tables of `schema`, in order, without
/// touching the database.
pub fn preview_schema_changes(
    engine: EngineKind,
    schema: &str,
    changes: &[SchemaChange],
) -> Result<Vec<DdlStatement>, ApplySchemaChangesError> {
    Ok(build_schema_changes(engine, schema, changes)?)
}

/// Applies `changes` to tables of `schema`.
///
/// Every statement is built before anything is sent, so an invalid change touches nothing. Where DDL is
/// transactional (PostgreSQL) the batch runs in one transaction and the first failure rolls it all back.
/// Elsewhere (MySQL, which commits each DDL statement) the statements run one by one and the first failure
/// stops the batch, leaving the statements before it applied; a table's consecutive changes share one
/// statement where they can, so they are applied together or not at all. Changes the engine can only make by
/// recreating the table (SQLite) go through `rebuild`. The caller must hold the session exclusively
/// (see `SessionPool::exclusive`), so no other statement runs in between.
pub async fn apply_schema_changes(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    changes: &[SchemaChange],
) -> Result<(), ApplySchemaChangesError> {
    let dialect = engine_dialect(engine).ddl;
    if changes.iter().any(|change| dialect.rebuilds_table(change)) {
        return apply_with_rebuilds(session, engine, schema, changes).await;
    }
    let statements = build_schema_changes(engine, schema, changes)?;
    if statements.is_empty() {
        return Ok(());
    }
    if !transactional_ddl(engine) {
        for statement in &statements {
            run(session, &statement.sql).await.map_err(|source| {
                ApplySchemaChangesError::ChangeFailed {
                    index: statement.change,
                    last: statement.last_change,
                    applied: statement.change,
                    source,
                }
            })?;
        }
        return Ok(());
    }

    run(session, "BEGIN")
        .await
        .map_err(|source| ApplySchemaChangesError::Transaction { source })?;
    for statement in &statements {
        if let Err(source) = run(session, &statement.sql).await {
            rollback(session).await;
            return Err(ApplySchemaChangesError::ChangeFailed {
                index: statement.change,
                last: statement.last_change,
                applied: 0,
                source,
            });
        }
    }
    if let Err(source) = run(session, "COMMIT").await {
        // A failed COMMIT usually ends the transaction already; rolling back makes sure of it.
        rollback(session).await;
        return Err(ApplySchemaChangesError::Transaction { source });
    }
    Ok(())
}

async fn run(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session.execute(sql, &[], &DiscardSink).await.map(|_| ())
}

/// The original error is what the user needs to see, so a failed rollback is only logged.
async fn rollback(session: &dyn Session) {
    if let Err(error) = run(session, "ROLLBACK").await {
        log::error!("ROLLBACK after a failed schema change failed: {error}");
    }
}

/// DDL returns no rows; anything a driver sends anyway is dropped.
struct DiscardSink;

impl BatchSink for DiscardSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, _rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddl::{ColumnDef, DdlError};
    use crate::drivers::fake::FakeSession;

    fn column(name: &str, data_type: &str) -> ColumnDef {
        ColumnDef {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
            default: None,
            auto_increment: false,
            on_update: None,
            comment: None,
            collation: None,
        }
    }

    fn add_column(table: &str, name: &str) -> SchemaChange {
        SchemaChange::AddColumn {
            table: table.into(),
            column: column(name, "text"),
        }
    }

    fn drop_table(table: &str) -> SchemaChange {
        SchemaChange::DropTable {
            table: table.into(),
        }
    }

    /// Changes the type of `items.name` to `text` from itself: an alter with no statement.
    fn no_op_alter() -> SchemaChange {
        SchemaChange::AlterColumn {
            table: "items".into(),
            before: column("name", "text"),
            after: column("name", "text"),
        }
    }

    const PG_ADD: &str = r#"ALTER TABLE "public"."items" ADD COLUMN "note" text"#;
    const PG_DROP: &str = r#"DROP TABLE "public"."old""#;
    const MYSQL_ADD: &str = "ALTER TABLE `shop`.`items` ADD COLUMN `note` text";
    const MYSQL_DROP: &str = "DROP TABLE `shop`.`old`";

    #[tokio::test]
    async fn postgres_applies_the_batch_inside_one_transaction() {
        let session = FakeSession::with_rows(0, 1);

        apply_schema_changes(
            &session,
            EngineKind::Postgres,
            "public",
            &[add_column("items", "note"), drop_table("old")],
        )
        .await
        .unwrap();

        assert_eq!(session.executed(), vec!["BEGIN", PG_ADD, PG_DROP, "COMMIT"]);
    }

    #[tokio::test]
    async fn postgres_rolls_everything_back_on_the_first_failure() {
        let session = FakeSession::with_rows(0, 1).failing_on("DROP TABLE");

        let result = apply_schema_changes(
            &session,
            EngineKind::Postgres,
            "public",
            &[add_column("items", "note"), drop_table("old")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 1,
                last: 1,
                applied: 0,
                source: DriverError::Query { .. }
            })
        ));
        assert_eq!(
            session.executed(),
            vec!["BEGIN", PG_ADD, PG_DROP, "ROLLBACK"]
        );
    }

    #[tokio::test]
    async fn postgres_reports_a_failed_commit_as_a_transaction_error() {
        let session = FakeSession::with_rows(0, 1).failing_on("COMMIT");

        let result = apply_schema_changes(
            &session,
            EngineKind::Postgres,
            "public",
            &[drop_table("old")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::Transaction { .. })
        ));
        assert_eq!(
            session.executed().last().map(String::as_str),
            Some("ROLLBACK")
        );
    }

    #[tokio::test]
    async fn mysql_runs_each_statement_without_a_transaction() {
        let session = FakeSession::with_rows(0, 1);

        apply_schema_changes(
            &session,
            EngineKind::MySql,
            "shop",
            &[add_column("items", "note"), drop_table("old")],
        )
        .await
        .unwrap();

        assert_eq!(session.executed(), vec![MYSQL_ADD, MYSQL_DROP]);
    }

    #[tokio::test]
    async fn mysql_stops_at_the_first_failure_and_counts_what_stays_applied() {
        let session = FakeSession::with_rows(0, 1).failing_on("DROP TABLE");

        let result = apply_schema_changes(
            &session,
            EngineKind::MySql,
            "shop",
            &[
                add_column("items", "note"),
                drop_table("old"),
                add_column("items", "extra"),
            ],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 1,
                applied: 1,
                ..
            })
        ));
        assert_eq!(session.executed(), vec![MYSQL_ADD, MYSQL_DROP]);
    }

    #[tokio::test]
    async fn mysql_sends_a_tables_consecutive_changes_as_one_statement_and_reports_them_together() {
        let session = FakeSession::with_rows(0, 1).failing_on("`extra`");

        let result = apply_schema_changes(
            &session,
            EngineKind::MySql,
            "shop",
            &[
                drop_table("old"),
                add_column("items", "note"),
                add_column("items", "extra"),
            ],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 1,
                last: 2,
                applied: 1,
                ..
            })
        ));
        assert_eq!(
            session.executed(),
            vec![
                MYSQL_DROP,
                "ALTER TABLE `shop`.`items` ADD COLUMN `note` text, ADD COLUMN `extra` text"
            ]
        );
    }

    #[tokio::test]
    async fn a_failure_reports_the_index_of_its_change_not_of_its_statement() {
        let session = FakeSession::with_rows(0, 1).failing_on("DROP TABLE");

        let result = apply_schema_changes(
            &session,
            EngineKind::MySql,
            "shop",
            &[no_op_alter(), drop_table("old")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::ChangeFailed {
                index: 1,
                applied: 1,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn an_invalid_change_sends_nothing_to_the_server() {
        let session = FakeSession::with_rows(0, 1);

        let result = apply_schema_changes(
            &session,
            EngineKind::Postgres,
            "public",
            &[add_column("items", "note"), drop_table(" ")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplySchemaChangesError::InvalidChange(
                InvalidSchemaChange {
                    index: 1,
                    error: DdlError::EmptyName
                }
            ))
        ));
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_batch_with_no_statements_opens_no_transaction() {
        let session = FakeSession::with_rows(0, 1);

        apply_schema_changes(&session, EngineKind::Postgres, "public", &[no_op_alter()])
            .await
            .unwrap();

        assert!(session.executed().is_empty());
    }

    #[test]
    fn preview_lists_each_statement_with_its_change() {
        let preview = preview_schema_changes(
            EngineKind::Postgres,
            "public",
            &[no_op_alter(), add_column("items", "note")],
        )
        .unwrap();

        assert_eq!(
            preview,
            vec![DdlStatement {
                change: 1,
                last_change: 1,
                sql: PG_ADD.into()
            }]
        );
    }
}
