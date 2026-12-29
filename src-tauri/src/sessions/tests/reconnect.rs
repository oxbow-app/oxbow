//! Replacing a lost connection, and what a lost transaction means for the next statement.

use std::time::Duration;

use crate::drivers::contract::RecordingSink;
use crate::sessions::*;

use super::fixture::*;

fn reset(result: Result<impl std::fmt::Debug, SessionError>) -> ConnectionReset {
    match result {
        Err(SessionError::ConnectionReset(reset)) => reset,
        other => panic!("expected a connection reset, got {other:?}"),
    }
}

#[tokio::test]
async fn a_connection_dropped_while_idle_is_replaced_before_the_next_statement() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();

    // Known lost from a failed schema read (no ping needed): the statement runs on a new connection.
    let _ = fx.catalog.schema(&session_id).await;
    let run = fx.run(&session_id, "select * from items").await.unwrap();

    assert_eq!(run.summary.rows_returned, 5);
    assert_eq!(fx.server.connects(), 2);
}

#[tokio::test]
async fn an_idle_connection_is_pinged_and_replaced_before_the_statement_is_sent() {
    let fx = Fixture::build(RESULT_ROW_CAP, Duration::ZERO);
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();

    let run = fx.run(&session_id, "select * from items").await.unwrap();

    assert_eq!(run.summary.rows_returned, 5);
    assert_eq!(
        fx.events(),
        [
            ConnectionEvent::Reconnecting {
                session_id: session_id.clone()
            },
            ConnectionEvent::Reconnected {
                session_id,
                transaction_lost: false
            }
        ]
    );
}

#[tokio::test]
async fn without_the_idle_ping_a_dead_connection_fails_the_statement_and_is_replaced() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();

    let reset = reset(fx.run(&session_id, "select * from items").await);

    assert!(!reset.transaction_lost);
    assert_eq!(reset.reconnect_error, None);
    assert!(fx.run(&session_id, "select * from items").await.is_ok());
}

#[tokio::test]
async fn a_statement_whose_connection_drops_is_not_run_again() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.lose_on("delete", false);

    let reset = reset(fx.run(&session_id, "delete from items").await);

    assert!(reset.statement_may_have_run);
    assert_eq!(reset.reconnect_error, None);
    assert!(reset.to_string().contains("may or may not have run"));
    assert_eq!(fx.server.connects(), 2, "reconnected once, nothing re-run");
    assert_eq!(
        fx.pool.connection_status(&session_id).unwrap(),
        ConnectionStatus::Connected
    );
}

#[tokio::test]
async fn a_transaction_lost_under_a_statement_is_reported_with_it() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.run(&session_id, "BEGIN").await.unwrap();
    fx.server.lose_on("update", false);

    let reset = reset(fx.run(&session_id, "update items set name = 'x'").await);

    assert!(reset.transaction_lost);
    assert!(reset.to_string().contains("transaction was rolled back"));
    assert!(
        fx.run(&session_id, "select * from items").await.is_ok(),
        "reported once, then the session is usable"
    );
}

#[tokio::test]
async fn a_transaction_lost_while_idle_fails_the_next_statement_once() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.run(&session_id, "BEGIN").await.unwrap();
    fx.server.kill_connections();
    // A schema read finds the loss and reconnects; the transaction is gone with the old connection.
    fx.catalog.schema(&session_id).await.unwrap();

    let reset = reset(fx.run(&session_id, "update items set name = 'x'").await);

    assert!(reset.transaction_lost);
    assert!(!reset.statement_may_have_run);
    assert!(
        fx.run(&session_id, "update items set name = 'x'")
            .await
            .is_ok()
    );
    assert!(fx.events().contains(&ConnectionEvent::Reconnected {
        session_id,
        transaction_lost: true
    }));
}

#[tokio::test]
async fn a_lost_transaction_also_stops_grid_edits_and_exports() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.run(&session_id, "BEGIN").await.unwrap();
    fx.server.kill_connections();
    fx.catalog.schema(&session_id).await.unwrap();

    let result = fx.pool.exclusive(&session_id).await;

    assert!(matches!(result, Err(SessionError::ConnectionReset(_))));
}

#[tokio::test]
async fn a_browse_whose_connection_drops_before_sending_runs_once_more() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.lose_on("items", false);
    let sink = RecordingSink::default();

    let result = fx.browse(&session_id, &sink).await.unwrap();

    assert_eq!(result.summary.rows_returned, 5);
    assert_eq!(sink.events().len(), 4, "columns and three batches, once");
    assert_eq!(fx.server.connects(), 2);
}

#[tokio::test]
async fn a_browse_whose_connection_drops_after_sending_columns_is_not_retried() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.lose_on("items", true);

    let reset = reset(fx.browse(&session_id, &RecordingSink::default()).await);

    assert!(!reset.statement_may_have_run);
    assert_eq!(reset.reconnect_error, None);
    assert!(
        fx.browse(&session_id, &RecordingSink::default())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn schema_reads_run_again_on_the_new_connection() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();

    let columns = fx.catalog.columns(&session_id, "public", "items").await;

    assert_eq!(columns.unwrap().len(), 2);
}

#[tokio::test]
async fn a_failed_reconnect_reports_the_session_lost_and_the_next_use_tries_again() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();
    fx.server.refuse_connections(true);

    let reset = reset(fx.run(&session_id, "select * from items").await);
    assert!(reset.reconnect_error.is_some());
    assert!(reset.to_string().contains("Reconnecting failed"));
    assert_eq!(
        fx.pool.connection_status(&session_id).unwrap(),
        ConnectionStatus::Lost
    );
    assert!(matches!(
        fx.events().last(),
        Some(ConnectionEvent::ReconnectFailed { .. })
    ));

    fx.server.refuse_connections(false);
    assert!(fx.run(&session_id, "select * from items").await.is_ok());
    assert_eq!(
        fx.pool.connection_status(&session_id).unwrap(),
        ConnectionStatus::Connected
    );
}

#[tokio::test]
async fn the_new_connection_keeps_the_database_and_the_time_zone() {
    let fx = Fixture::new();
    fx.save("c1", None);
    let old = fx.pool.open("c1").await.unwrap();
    let session_id = fx.pool.switch_database(&old, "other").await.unwrap();
    fx.run(&session_id, "SET TIME ZONE 'Europe/Paris'")
        .await
        .unwrap();
    fx.server.kill_connections();

    fx.pool.reconnect(&session_id).await.unwrap();

    assert_eq!(
        fx.pool.time_zone(&session_id).unwrap().as_deref(),
        Some("Europe/Paris")
    );
    let databases = fx.catalog.list_databases(&session_id).await.unwrap();
    assert!(
        databases
            .iter()
            .any(|database| database.name == "other" && database.is_current)
    );
}

#[tokio::test]
async fn reconnect_on_a_healthy_session_keeps_its_connection() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;

    let status = fx.pool.reconnect(&session_id).await.unwrap();

    assert_eq!(status, ConnectionStatus::Connected);
    assert_eq!(fx.server.connects(), 1);
    assert!(fx.events().is_empty());
}

#[tokio::test]
async fn reconnect_replaces_a_dropped_connection() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.server.kill_connections();

    let status = fx.pool.reconnect(&session_id).await.unwrap();

    assert_eq!(status, ConnectionStatus::Connected);
    assert_eq!(fx.server.connects(), 2);
}
