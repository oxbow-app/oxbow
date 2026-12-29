//! Running statements: streaming, the result buffer, sorting, pausing and read-only refusals.

use std::sync::Arc;
use std::time::Duration;

use crate::domain::{Cell, EngineKind, SortKey};
use crate::drivers::BatchSink;
use crate::drivers::contract::RecordingSink;
use crate::sessions::*;
use crate::sql::ReadOnlyRefusal;

use super::fixture::*;

#[tokio::test]
async fn run_streams_rows_to_the_sink() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();
    let sink = Arc::new(RecordingSink::default());

    let summary = fx
        .runner
        .run(
            &session_id,
            "select * from items",
            &[],
            None,
            Arc::clone(&sink) as Arc<dyn BatchSink>,
            Arc::new(|_| {}),
        )
        .await
        .unwrap();

    assert_eq!(summary.summary.rows_returned, 5);
    assert_eq!(summary.rows_buffered, 5);
    assert!(!summary.truncated);
    assert_eq!(summary.page_size, 100);
    assert_eq!(
        sink.events().len(),
        4,
        "columns, then three batches of 2, 2 and 1"
    );
}

#[tokio::test]
async fn fetch_page_serves_the_buffered_rows_without_running_anything() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;

    let page = fx.runner.fetch_page(&run.result_id, 3, None).unwrap();

    assert_eq!(page.rows.len(), 2);
    assert_eq!(page.offset, 3);
    assert!(!page.has_more);
}

#[tokio::test]
async fn fetch_page_past_the_end_is_empty_and_an_unknown_result_is_an_error() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;

    let page = fx.runner.fetch_page(&run.result_id, 99, None).unwrap();

    assert!(page.rows.is_empty());
    assert!(matches!(
        fx.runner.fetch_page("result-404", 0, None),
        Err(SessionError::ResultNotFound { .. })
    ));
}

/// Runs `future` or fails the test after a few seconds, so a paused statement that kept the session
/// fails instead of hanging.
async fn soon<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), future)
        .await
        .expect("the session is not held by a paused statement")
}

fn no_progress() -> Progress {
    Arc::new(|_| {})
}

#[tokio::test]
async fn a_result_over_the_cap_pauses_at_the_cap_and_can_fetch_more() {
    let fx = Fixture::with_cap(3);
    let (_, run) = open_and_run(&fx).await;

    assert!(run.truncated);
    assert!(run.can_fetch_more);
    assert_eq!(run.rows_buffered, 3);
    assert!(!run.summary.stopped_early);
    assert_eq!(
        fx.runner
            .fetch_page(&run.result_id, 0, None)
            .unwrap()
            .rows
            .len(),
        3
    );
}

#[tokio::test]
async fn fetch_more_reads_on_from_the_same_run() {
    let fx = Fixture::with_cap(3);
    let (_, run) = open_and_run(&fx).await;

    let one = fx
        .runner
        .fetch_more(&run.result_id, Some(1), no_progress())
        .await
        .unwrap();
    assert_eq!(one.rows_buffered, 4);
    assert!(one.can_fetch_more);
    let rest = fx
        .runner
        .fetch_more(&run.result_id, None, no_progress())
        .await
        .unwrap();

    assert_eq!(rest.rows_buffered, 5);
    assert!(!rest.can_fetch_more);
    assert!(!rest.truncated);
    let page = fx.runner.fetch_page(&run.result_id, 0, None).unwrap();
    assert_eq!(page.rows.len(), 5);
    assert_eq!(page.rows[4][0], Cell::Int(5));
}

fn ids_of(page: &FetchedPage) -> Vec<Cell> {
    page.rows.iter().map(|row| row[0].clone()).collect()
}

fn id_key(direction: crate::domain::SortDirection) -> SortKey {
    SortKey {
        column: "id".into(),
        direction,
    }
}

#[tokio::test]
async fn sorting_a_result_serves_its_pages_in_that_order_until_cleared() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;
    let descending = id_key(crate::domain::SortDirection::Desc);

    let applied = fx
        .runner
        .sort_result(&run.result_id, vec![descending.clone()])
        .await
        .unwrap();
    let sorted = fx.runner.fetch_page(&run.result_id, 0, Some(2)).unwrap();
    fx.runner
        .sort_result(&run.result_id, Vec::new())
        .await
        .unwrap();
    let cleared = fx.runner.fetch_page(&run.result_id, 0, Some(2)).unwrap();

    assert_eq!(applied, [descending]);
    assert_eq!(ids_of(&sorted), [Cell::Int(5), Cell::Int(4)]);
    assert_eq!(ids_of(&cleared), [Cell::Int(1), Cell::Int(2)]);
}

#[tokio::test]
async fn a_sort_key_naming_no_column_is_left_out() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;
    let missing = SortKey {
        column: "missing".into(),
        direction: crate::domain::SortDirection::Asc,
    };

    let applied = fx
        .runner
        .sort_result(&run.result_id, vec![missing])
        .await
        .unwrap();

    assert!(applied.is_empty());
    assert!(matches!(
        fx.runner.sort_result("result-404", Vec::new()).await,
        Err(SessionError::ResultNotFound { .. })
    ));
}

#[tokio::test]
async fn fetching_more_sorts_the_new_rows_in_with_the_loaded_ones() {
    let fx = Fixture::with_cap(3);
    let (_, run) = open_and_run(&fx).await;
    fx.runner
        .sort_result(
            &run.result_id,
            vec![id_key(crate::domain::SortDirection::Desc)],
        )
        .await
        .unwrap();
    assert_eq!(
        ids_of(&fx.runner.fetch_page(&run.result_id, 0, None).unwrap()),
        [Cell::Int(3), Cell::Int(2), Cell::Int(1)]
    );

    fx.runner
        .fetch_more(&run.result_id, None, no_progress())
        .await
        .unwrap();

    assert_eq!(
        ids_of(&fx.runner.fetch_page(&run.result_id, 0, None).unwrap()),
        [
            Cell::Int(5),
            Cell::Int(4),
            Cell::Int(3),
            Cell::Int(2),
            Cell::Int(1)
        ]
    );
}

#[tokio::test]
async fn another_statement_closes_a_paused_one_and_keeps_its_rows() {
    let fx = Fixture::with_cap(3);
    let (session_id, run) = open_and_run(&fx).await;

    soon(fx.run(&session_id, "select * from items"))
        .await
        .unwrap();
    let more = fx
        .runner
        .fetch_more(&run.result_id, None, no_progress())
        .await
        .unwrap();

    assert!(!more.can_fetch_more);
    assert!(more.truncated);
    assert_eq!(more.rows_buffered, 3);
}

#[tokio::test]
async fn a_schema_read_closes_a_paused_statement() {
    let fx = Fixture::with_cap(3);
    let (session_id, run) = open_and_run(&fx).await;

    soon(fx.catalog.schema(&session_id)).await.unwrap();
    let more = fx
        .runner
        .fetch_more(&run.result_id, None, no_progress())
        .await
        .unwrap();

    assert!(!more.can_fetch_more);
}

#[tokio::test]
async fn releasing_a_paused_result_frees_the_session() {
    let fx = Fixture::with_cap(3);
    let (session_id, run) = open_and_run(&fx).await;

    fx.runner.release_result(&run.result_id);

    soon(fx.run(&session_id, "select * from items"))
        .await
        .unwrap();
    assert!(matches!(
        fx.runner
            .fetch_more(&run.result_id, None, no_progress())
            .await,
        Err(SessionError::ResultNotFound { .. })
    ));
}

#[tokio::test]
async fn a_spent_memory_budget_pauses_the_run_and_refuses_to_fetch_more() {
    let fx = Fixture::build_with(EngineKind::Postgres, |builder| {
        builder.with_result_memory_budget(0)
    });
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let run = fx
        .runner
        .run(
            &session_id,
            "select * from items",
            &[],
            Some(1),
            Arc::new(RecordingSink::default()),
            no_progress(),
        )
        .await
        .unwrap();
    let more = fx
        .runner
        .fetch_more(&run.result_id, None, no_progress())
        .await
        .unwrap();

    assert_eq!(run.rows_buffered, 1, "the first page is always kept");
    assert!(run.at_memory_limit);
    assert!(run.can_fetch_more);
    assert_eq!(more.rows_buffered, 1);
    assert!(more.at_memory_limit);
    assert!(more.can_fetch_more, "the statement stays open for later");
}

#[tokio::test]
async fn a_result_exactly_at_the_cap_is_not_truncated() {
    let fx = Fixture::with_cap(5);
    let (_, run) = open_and_run(&fx).await;

    assert!(!run.truncated);
    assert_eq!(run.rows_buffered, 5);
}

#[tokio::test]
async fn release_result_frees_it_and_is_idempotent() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;

    fx.runner.release_result(&run.result_id);
    fx.runner.release_result(&run.result_id);

    assert!(matches!(
        fx.runner.fetch_page(&run.result_id, 0, None),
        Err(SessionError::ResultNotFound { .. })
    ));
}

#[tokio::test]
async fn closing_a_session_frees_its_results_only() {
    let fx = Fixture::new();
    let (first, run) = open_and_run(&fx).await;
    let second = fx.pool.open("c1").await.unwrap();
    let kept = fx
        .runner
        .run(
            &second,
            "select 1",
            &[],
            None,
            Arc::new(RecordingSink::default()),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();

    fx.pool.close(&first).await.unwrap();

    assert!(fx.runner.fetch_page(&run.result_id, 0, None).is_err());
    assert!(fx.runner.fetch_page(&kept.result_id, 0, None).is_ok());
}

#[tokio::test]
async fn closing_a_connection_frees_the_results_of_its_sessions() {
    let fx = Fixture::new();
    let (_, run) = open_and_run(&fx).await;

    fx.pool.close_for_connection("c1").await;

    assert!(fx.runner.fetch_page(&run.result_id, 0, None).is_err());
}

#[tokio::test]
async fn a_run_says_whether_its_statement_changes_the_schema() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;

    let select = fx.run(&session_id, "select * from items").await.unwrap();
    let create = fx
        .run(&session_id, "create table t (id int)")
        .await
        .unwrap();
    let insert = fx
        .run(&session_id, "insert into t values (1)")
        .await
        .unwrap();

    assert!(!select.changes_schema);
    assert!(create.changes_schema);
    assert!(!insert.changes_schema);
}

#[tokio::test]
async fn a_read_only_connection_refuses_a_write_without_sending_it() {
    let fx = Fixture::new();
    let session_id = open_read_only_session(&fx).await;

    let insert = fx.run(&session_id, "insert into t values (1)").await;
    let select = fx.run(&session_id, "select * from items").await.unwrap();

    assert!(matches!(
        insert,
        Err(SessionError::ReadOnly(ReadOnlyRefusal::ChangesData))
    ));
    assert_eq!(select.summary.rows_returned, 5);
    assert_eq!(select.edit_target, None);
}
