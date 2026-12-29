//! Browsing tables and counting their rows.

use crate::domain::TableView;
use crate::drivers::contract::RecordingSink;
use crate::sessions::*;

use super::fixture::*;

#[tokio::test]
async fn browse_table_pages_through_the_service() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();

    let result = fx
        .tables
        .browse_table(
            &session_id,
            TableTarget {
                schema: "public",
                table: "items",
                view: &TableView::default(),
            },
            PageRequest {
                offset: 0,
                page_size: None,
                cursor: None,
            },
            &RecordingSink::default(),
        )
        .await
        .unwrap();

    assert_eq!(result.summary.rows_returned, 5);
    assert!(!result.has_more);
    assert!(result.stable_order);
}

#[tokio::test]
async fn a_row_count_runs_on_a_connection_of_its_own() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let session_id = fx.pool.open("c1").await.unwrap();
    let view = TableView::default();
    let target = TableTarget {
        schema: "public",
        table: "items",
        view: &view,
    };

    let rows = fx
        .tables
        .count_table_rows(&session_id, "count-1", target)
        .await
        .unwrap();

    assert_eq!(rows, 5);
    assert_eq!(fx.server.connects(), 2);
    // The id is free again once the count ended, and a cancel of it is a no-op.
    fx.tables.cancel_row_count("count-1").await.unwrap();
    assert!(
        fx.tables
            .count_table_rows(&session_id, "count-1", target)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_row_count_of_an_unknown_session_fails_before_connecting() {
    let fx = Fixture::new();
    let view = TableView::default();

    let result = fx
        .tables
        .count_table_rows(
            "session-404",
            "count-1",
            TableTarget {
                schema: "public",
                table: "items",
                view: &view,
            },
        )
        .await;

    assert!(matches!(result, Err(SessionError::SessionNotFound { .. })));
    assert_eq!(fx.server.connects(), 0);
}

#[tokio::test]
async fn a_read_only_connection_browses_without_edits() {
    let fx = Fixture::new();
    let session_id = open_read_only_session(&fx).await;

    let result = fx
        .browse(&session_id, &RecordingSink::default())
        .await
        .unwrap();

    assert!(!result.editable);
}
