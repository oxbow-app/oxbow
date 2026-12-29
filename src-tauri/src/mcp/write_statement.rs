//! Running one agent row change: in its own transaction, committed when the statement succeeds and rolled
//! back when anything fails, with a timeout. The caller holds the session exclusively and has already checked
//! that the statement is one plain `INSERT`, `UPDATE` or `DELETE` (`sql::classify_row_change`).

use std::time::Duration;

use crate::domain::DriverError;
use crate::drivers::Session;

use super::read_query::Discard;

/// Both engines accept this form. `READ WRITE` says so even where the session's default is read only.
const BEGIN_READ_WRITE: &str = "START TRANSACTION READ WRITE";

/// Runs `sql` between `START TRANSACTION READ WRITE` and `COMMIT`, or `ROLLBACK` when it fails, and returns
/// the rows it affected. Rows the statement returns are discarded; the classifier keeps `RETURNING` out.
pub async fn run_row_change(
    session: &dyn Session,
    sql: &str,
    timeout: Duration,
) -> Result<u64, DriverError> {
    session.execute(BEGIN_READ_WRITE, &[], &Discard).await?;
    let summary = match session
        .execute_with_timeout(sql, &[], &Discard, Some(timeout))
        .await
    {
        Ok(summary) => summary,
        Err(error) => {
            // Whatever failed (the database refused, the timeout, a cancel), nothing of it is kept, and the
            // session is ready for the next call.
            rollback(session).await;
            return Err(error);
        }
    };
    if let Err(error) = session.execute("COMMIT", &[], &Discard).await {
        // A commit that fails (a deferred constraint, a lost connection) has written nothing; the rollback
        // only makes sure no transaction stays open.
        rollback(session).await;
        return Err(error);
    }
    Ok(summary.rows_affected.unwrap_or(0))
}

async fn rollback(session: &dyn Session) {
    if let Err(error) = session.execute("ROLLBACK", &[], &Discard).await {
        log::error!("ROLLBACK after an MCP row change failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::fake::FakeSession;

    const TIMEOUT: Duration = Duration::from_secs(5);

    #[tokio::test]
    async fn a_change_that_succeeds_is_committed_and_reports_its_count() {
        let session = FakeSession::with_rows(0, 10).affecting("UPDATE", 3);
        let affected = run_row_change(&session, "UPDATE t SET a = 1", TIMEOUT)
            .await
            .unwrap();
        assert_eq!(affected, 3);
        assert_eq!(
            session.executed(),
            [BEGIN_READ_WRITE, "UPDATE t SET a = 1", "COMMIT"]
        );
    }

    #[tokio::test]
    async fn a_change_that_fails_is_rolled_back() {
        let session = FakeSession::with_rows(0, 10).failing_on("INSERT");
        let error = run_row_change(&session, "INSERT INTO t VALUES (1)", TIMEOUT)
            .await
            .unwrap_err();
        assert!(matches!(error, DriverError::Query { .. }), "{error:?}");
        assert_eq!(
            session.executed(),
            [BEGIN_READ_WRITE, "INSERT INTO t VALUES (1)", "ROLLBACK"]
        );
    }

    #[tokio::test]
    async fn a_commit_that_fails_is_reported_and_rolled_back() {
        let session = FakeSession::with_rows(0, 10).failing_on("COMMIT");
        let error = run_row_change(&session, "DELETE FROM t", TIMEOUT).await;
        assert!(error.is_err());
        assert_eq!(
            session.executed(),
            [BEGIN_READ_WRITE, "DELETE FROM t", "COMMIT", "ROLLBACK"]
        );
    }

    #[tokio::test]
    async fn the_change_runs_with_the_timeout() {
        let session = FakeSession::with_rows(0, 10);
        run_row_change(&session, "DELETE FROM t", TIMEOUT)
            .await
            .unwrap();
        assert_eq!(session.timeouts(), [None, Some(TIMEOUT), None]);
    }
}
