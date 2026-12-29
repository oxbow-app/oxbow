use serde::Serialize;

use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};
use crate::edits::{
    EditError, PendingChange, Statement, TableRef, build_statements, inline_statement,
};
use crate::export::sql_literal;

/// Why a set of grid edits was not applied. In every case nothing was committed.
#[derive(Debug, thiserror::Error)]
pub enum ApplyEditsError {
    /// Change `index` (counting from 0) could not be turned into SQL. Nothing was sent to the server.
    #[error("change {index} is invalid: {source}")]
    InvalidChange {
        index: usize,
        #[source]
        source: EditError,
    },
    /// The server rejected change `index`; the transaction was rolled back.
    #[error("change {index} failed: {source}")]
    ChangeFailed {
        index: usize,
        #[source]
        source: DriverError,
    },
    /// Update or delete `index` matched `rows_affected` rows instead of exactly one, so the grid was stale
    /// or the key is not unique; the transaction was rolled back.
    #[error("change {index} affected {rows_affected:?} rows instead of 1")]
    RowCountMismatch {
        index: usize,
        rows_affected: Option<u64>,
    },
    /// `BEGIN` or `COMMIT` failed.
    #[error("the transaction failed: {source}")]
    Transaction {
        #[source]
        source: DriverError,
    },
}

/// Applies `changes` to `table` in one transaction and returns the total rows affected.
///
/// All statements are built before anything is sent, so an invalid change never opens a transaction. The
/// first failing change, and any update or delete that does not affect exactly one row, rolls everything
/// back. The caller must hold the session exclusively (see `SessionPool::exclusive`), so no other
/// statement runs inside the transaction.
///
/// When the session already has a transaction open (the user's, in manual commit mode or after a `BEGIN`),
/// the changes go inside it under a savepoint instead: a failure rolls back to the savepoint, and success
/// releases it, leaving the changes to the user's own `COMMIT` or `ROLLBACK`. A `BEGIN` and `COMMIT` of
/// their own would end the user's transaction (MySQL commits it on `BEGIN`, PostgreSQL on `COMMIT`).
pub async fn apply_edits(
    session: &dyn Session,
    engine: EngineKind,
    table: &TableRef,
    changes: &[PendingChange],
) -> Result<u64, ApplyEditsError> {
    let statements = build_each(engine, table, changes)?;
    if statements.is_empty() {
        return Ok(0);
    }
    let scope = EditScope::for_session(session);

    run_control(session, scope.begin())
        .await
        .map_err(|source| ApplyEditsError::Transaction { source })?;

    let mut total = 0;
    for (index, (change, statement)) in changes.iter().zip(&statements).enumerate() {
        let outcome = session
            .execute(&statement.sql, &statement.params, &DiscardSink)
            .await;
        let summary = match outcome {
            Ok(summary) => summary,
            Err(source) => {
                scope.undo(session).await;
                return Err(ApplyEditsError::ChangeFailed { index, source });
            }
        };
        let must_match_one_row = !matches!(change, PendingChange::Insert { .. });
        if must_match_one_row && summary.rows_affected != Some(1) {
            scope.undo(session).await;
            return Err(ApplyEditsError::RowCountMismatch {
                index,
                rows_affected: summary.rows_affected,
            });
        }
        total += summary.rows_affected.unwrap_or(0);
    }

    if let Err(source) = run_control(session, scope.finish()).await {
        // A failed COMMIT usually ends the transaction already; rolling back makes sure of it.
        scope.undo(session).await;
        return Err(ApplyEditsError::Transaction { source });
    }
    Ok(total)
}

/// Where a set of edits is all or nothing: a transaction of its own, or a savepoint inside the open one.
/// `SAVEPOINT`, `ROLLBACK TO SAVEPOINT` and `RELEASE SAVEPOINT` read the same on every engine Oxbow supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditScope {
    Transaction,
    Savepoint,
}

impl EditScope {
    fn for_session(session: &dyn Session) -> Self {
        if session.snapshot().in_transaction {
            Self::Savepoint
        } else {
            Self::Transaction
        }
    }

    fn begin(self) -> &'static str {
        match self {
            Self::Transaction => "BEGIN",
            Self::Savepoint => "SAVEPOINT oxbow_grid_edits",
        }
    }

    fn finish(self) -> &'static str {
        match self {
            Self::Transaction => "COMMIT",
            Self::Savepoint => "RELEASE SAVEPOINT oxbow_grid_edits",
        }
    }

    /// Undoes the edits. The original error is what the user needs to see, so a failed rollback is only
    /// logged. Inside the user's transaction only the edits are undone, and the transaction stays open.
    async fn undo(self, session: &dyn Session) {
        let statements: &[&str] = match self {
            Self::Transaction => &["ROLLBACK"],
            Self::Savepoint => &[
                "ROLLBACK TO SAVEPOINT oxbow_grid_edits",
                "RELEASE SAVEPOINT oxbow_grid_edits",
            ],
        };
        for sql in statements {
            if let Err(error) = run_control(session, sql).await {
                log::error!("{sql} after a failed edit failed: {error}");
                return;
            }
        }
    }
}

/// A statement `apply_edits` would run for one change: its SQL with placeholders and its parameters, as
/// sent to the server, and `rendered`, the same SQL with the values written inline, for display only.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPreview {
    pub sql: String,
    pub params: Vec<Cell>,
    pub rendered: String,
}

/// The statements `apply_edits` would run for `changes`, in order, without touching the database.
pub fn preview_edits(
    engine: EngineKind,
    table: &TableRef,
    changes: &[PendingChange],
) -> Result<Vec<EditPreview>, ApplyEditsError> {
    let statements = build_each(engine, table, changes)?;
    changes
        .iter()
        .zip(statements)
        .enumerate()
        .map(|(index, (change, statement))| {
            let rendered = inline_statement(engine, table, change, sql_literal)
                .map_err(|source| ApplyEditsError::InvalidChange { index, source })?;
            Ok(EditPreview {
                sql: statement.sql,
                params: statement.params,
                rendered,
            })
        })
        .collect()
}

/// One statement per change, or the index of the first change that cannot be built.
fn build_each(
    engine: EngineKind,
    table: &TableRef,
    changes: &[PendingChange],
) -> Result<Vec<Statement>, ApplyEditsError> {
    changes
        .iter()
        .enumerate()
        .map(|(index, change)| {
            build_statements(engine, table, std::slice::from_ref(change))
                .map(|built| {
                    built
                        .into_iter()
                        .next()
                        .expect("build_statements returns one statement per change")
                })
                .map_err(|source| ApplyEditsError::InvalidChange { index, source })
        })
        .collect()
}

async fn run_control(session: &dyn Session, sql: &str) -> Result<(), DriverError> {
    session.execute(sql, &[], &DiscardSink).await.map(|_| ())
}

/// Edit statements return no rows; anything a driver sends anyway is dropped.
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
    use crate::domain::Cell;
    use crate::drivers::fake::FakeSession;
    use crate::drivers::{QueryExecutor, SessionContinuity};

    fn table() -> TableRef {
        TableRef {
            schema: Some("public".into()),
            table: "items".into(),
        }
    }

    fn update(id: i64, name: &str) -> PendingChange {
        PendingChange::Update {
            key: vec![("id".into(), Cell::Int(id))],
            set: vec![("name".into(), Cell::Text(name.into()))],
            defaults: Vec::new(),
        }
    }

    fn delete(id: i64) -> PendingChange {
        PendingChange::Delete {
            key: vec![("id".into(), Cell::Int(id))],
        }
    }

    fn insert(name: &str) -> PendingChange {
        PendingChange::Insert {
            values: vec![("name".into(), Cell::Text(name.into()))],
        }
    }

    const UPDATE_SQL: &str = r#"UPDATE "public"."items" SET "name" = $1 WHERE "id" = $2"#;
    const DELETE_SQL: &str = r#"DELETE FROM "public"."items" WHERE "id" = $1"#;
    const INSERT_SQL: &str = r#"INSERT INTO "public"."items" ("name") VALUES ($1)"#;

    #[tokio::test]
    async fn applies_every_change_inside_one_transaction() {
        let session = FakeSession::with_rows(0, 1);

        let total = apply_edits(
            &session,
            EngineKind::Postgres,
            &table(),
            &[update(1, "a"), insert("b"), delete(2)],
        )
        .await
        .unwrap();

        assert_eq!(total, 3);
        assert_eq!(
            session.executed(),
            vec!["BEGIN", UPDATE_SQL, INSERT_SQL, DELETE_SQL, "COMMIT"]
        );
    }

    #[tokio::test]
    async fn no_changes_run_no_statements() {
        let session = FakeSession::with_rows(0, 1);

        let total = apply_edits(&session, EngineKind::Postgres, &table(), &[])
            .await
            .unwrap();

        assert_eq!(total, 0);
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_failing_change_rolls_back_and_reports_its_index() {
        let session = FakeSession::with_rows(0, 1).failing_on("INSERT");

        let result = apply_edits(
            &session,
            EngineKind::Postgres,
            &table(),
            &[update(1, "a"), insert("b"), delete(2)],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplyEditsError::ChangeFailed {
                index: 1,
                source: DriverError::Query { .. }
            })
        ));
        assert_eq!(
            session.executed(),
            vec!["BEGIN", UPDATE_SQL, INSERT_SQL, "ROLLBACK"]
        );
    }

    #[tokio::test]
    async fn an_update_that_matches_no_row_rolls_back() {
        let session = FakeSession::with_rows(0, 1).affecting("UPDATE", 0);

        let result = apply_edits(
            &session,
            EngineKind::Postgres,
            &table(),
            &[delete(2), update(1, "a")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplyEditsError::RowCountMismatch {
                index: 1,
                rows_affected: Some(0)
            })
        ));
        assert_eq!(
            session.executed(),
            vec!["BEGIN", DELETE_SQL, UPDATE_SQL, "ROLLBACK"]
        );
    }

    #[tokio::test]
    async fn a_delete_that_matches_several_rows_rolls_back() {
        let session = FakeSession::with_rows(0, 1).affecting("DELETE", 3);

        let result = apply_edits(&session, EngineKind::Postgres, &table(), &[delete(2)]).await;

        assert!(matches!(
            result,
            Err(ApplyEditsError::RowCountMismatch {
                index: 0,
                rows_affected: Some(3)
            })
        ));
        assert_eq!(
            session.executed().last().map(String::as_str),
            Some("ROLLBACK")
        );
    }

    #[tokio::test]
    async fn an_insert_is_not_held_to_one_row() {
        let session = FakeSession::with_rows(0, 1).affecting("INSERT", 0);

        let total = apply_edits(&session, EngineKind::Postgres, &table(), &[insert("b")])
            .await
            .unwrap();

        assert_eq!(total, 0);
        assert_eq!(
            session.executed().last().map(String::as_str),
            Some("COMMIT")
        );
    }

    #[tokio::test]
    async fn an_invalid_change_sends_nothing_to_the_server() {
        let session = FakeSession::with_rows(0, 1);
        let keyless = PendingChange::Delete { key: Vec::new() };

        let result = apply_edits(
            &session,
            EngineKind::Postgres,
            &table(),
            &[update(1, "a"), keyless],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplyEditsError::InvalidChange {
                index: 1,
                source: EditError::MissingKey
            })
        ));
        assert!(session.executed().is_empty());
    }

    #[tokio::test]
    async fn a_failed_commit_is_a_transaction_error() {
        let session = FakeSession::with_rows(0, 1).failing_on("COMMIT");

        let result = apply_edits(&session, EngineKind::Postgres, &table(), &[update(1, "a")]).await;

        assert!(matches!(result, Err(ApplyEditsError::Transaction { .. })));
        assert_eq!(
            session.executed().last().map(String::as_str),
            Some("ROLLBACK")
        );
    }

    #[tokio::test]
    async fn statements_use_the_engine_dialect() {
        let session = FakeSession::with_rows(0, 1);

        apply_edits(&session, EngineKind::MySql, &table(), &[delete(2)])
            .await
            .unwrap();

        assert_eq!(
            session.executed()[1],
            "DELETE FROM `public`.`items` WHERE `id` = ?"
        );
    }

    fn tricky_update() -> PendingChange {
        PendingChange::Update {
            key: vec![("id".into(), Cell::Int(7))],
            set: vec![
                ("name".into(), Cell::Text(r"O'Brien \ co".into())),
                ("note".into(), Cell::Null),
                ("blob".into(), Cell::Bytes(vec![0x00, 0xab])),
            ],
            defaults: Vec::new(),
        }
    }

    #[test]
    fn postgres_preview_keeps_parameters_and_inlines_literals() {
        let preview = preview_edits(EngineKind::Postgres, &table(), &[tricky_update()]).unwrap();

        assert_eq!(
            preview,
            vec![EditPreview {
                sql: r#"UPDATE "public"."items" SET "name" = $1, "note" = $2, "blob" = $3 WHERE "id" = $4"#
                    .into(),
                params: vec![
                    Cell::Text(r"O'Brien \ co".into()),
                    Cell::Null,
                    Cell::Bytes(vec![0x00, 0xab]),
                    Cell::Int(7),
                ],
                rendered: r#"UPDATE "public"."items" SET "name" = 'O''Brien \ co', "note" = NULL, "blob" = '\x00ab' WHERE "id" = 7"#
                    .into(),
            }]
        );
    }

    #[test]
    fn mysql_preview_escapes_backslashes_and_uses_hex_bytes() {
        let preview = preview_edits(EngineKind::MySql, &table(), &[tricky_update()]).unwrap();

        assert_eq!(
            preview[0].sql,
            "UPDATE `public`.`items` SET `name` = ?, `note` = ?, `blob` = ? WHERE `id` = ?"
        );
        assert_eq!(
            preview[0].rendered,
            r"UPDATE `public`.`items` SET `name` = 'O''Brien \\ co', `note` = NULL, `blob` = X'00ab' WHERE `id` = 7"
        );
    }

    #[test]
    fn preview_lists_every_change_in_order() {
        let preview = preview_edits(
            EngineKind::Postgres,
            &table(),
            &[delete(2), update(1, "a"), insert("b")],
        )
        .unwrap();

        let rendered: Vec<&str> = preview.iter().map(|p| p.rendered.as_str()).collect();
        assert_eq!(
            rendered,
            vec![
                r#"DELETE FROM "public"."items" WHERE "id" = 2"#,
                r#"UPDATE "public"."items" SET "name" = 'a' WHERE "id" = 1"#,
                r#"INSERT INTO "public"."items" ("name") VALUES ('b')"#,
            ]
        );
    }

    #[test]
    fn preview_of_an_invalid_change_reports_its_index() {
        let keyless = PendingChange::Delete { key: Vec::new() };

        let result = preview_edits(EngineKind::MySql, &table(), &[update(1, "a"), keyless]);

        assert!(matches!(
            result,
            Err(ApplyEditsError::InvalidChange {
                index: 1,
                source: EditError::MissingKey
            })
        ));
    }

    /// A session with the user's transaction already open.
    async fn in_transaction(session: FakeSession) -> FakeSession {
        session.execute("BEGIN", &[], &DiscardSink).await.unwrap();
        session
    }

    #[tokio::test]
    async fn inside_an_open_transaction_edits_go_under_a_savepoint() {
        let session = in_transaction(FakeSession::with_rows(0, 1)).await;

        apply_edits(&session, EngineKind::Postgres, &table(), &[insert("b")])
            .await
            .unwrap();

        assert_eq!(
            session.executed()[1..],
            [
                "SAVEPOINT oxbow_grid_edits",
                INSERT_SQL,
                "RELEASE SAVEPOINT oxbow_grid_edits",
            ]
        );
        assert!(session.snapshot().in_transaction);
    }

    #[tokio::test]
    async fn a_failed_edit_inside_an_open_transaction_undoes_only_the_edits() {
        let session = in_transaction(FakeSession::with_rows(0, 1).failing_on("INSERT")).await;

        let result = apply_edits(
            &session,
            EngineKind::Postgres,
            &table(),
            &[update(1, "a"), insert("b")],
        )
        .await;

        assert!(matches!(
            result,
            Err(ApplyEditsError::ChangeFailed { index: 1, .. })
        ));
        assert_eq!(
            session.executed()[1..],
            [
                "SAVEPOINT oxbow_grid_edits",
                UPDATE_SQL,
                INSERT_SQL,
                "ROLLBACK TO SAVEPOINT oxbow_grid_edits",
                "RELEASE SAVEPOINT oxbow_grid_edits",
            ]
        );
        assert!(session.snapshot().in_transaction);
    }
}
