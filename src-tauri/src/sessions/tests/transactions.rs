//! Manual commit mode.

use std::sync::Arc;

use crate::domain::EngineKind;
use crate::drivers::contract::RecordingSink;
use crate::sessions::runner::opens_manual_transaction;
use crate::sessions::*;

use super::fixture::*;

#[tokio::test]
async fn manual_commit_keeps_statements_in_one_transaction_until_commit() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();

    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();
    fx.run(&session_id, "select * from items").await.unwrap();

    let open = fx.transaction(&session_id);
    assert!(open.manual_commit && open.open);
    assert_eq!(open.statements, 2);

    let ended = fx.transaction_control.commit(&session_id).await.unwrap();
    assert!(ended.manual_commit && !ended.open);
    assert_eq!(ended.statements, 0);
    assert_eq!(
        fx.transactions
            .lock()
            .unwrap()
            .last()
            .map(|event| &event.state),
        Some(&ended)
    );
}

#[tokio::test]
async fn rolling_back_ends_the_transaction_and_the_next_statement_opens_another() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();
    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();

    assert!(
        !fx.transaction_control
            .rollback(&session_id)
            .await
            .unwrap()
            .open
    );

    fx.run(&session_id, "update items set name = 'b'")
        .await
        .unwrap();
    assert_eq!(fx.transaction(&session_id).statements, 1);
}

#[tokio::test]
async fn manual_commit_opens_no_transaction_for_a_read_alone() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();

    fx.run(&session_id, "select * from items").await.unwrap();
    assert!(!fx.transaction(&session_id).open);

    fx.run(&session_id, "select * from items for update")
        .await
        .unwrap();
    assert!(
        fx.transaction(&session_id).open,
        "a row lock is not a plain read"
    );
}

#[test]
fn only_plain_reads_run_without_a_manual_transaction() {
    let opens = |sql| opens_manual_transaction(EngineKind::Postgres, sql);
    assert!(!opens("select * from items"));
    assert!(!opens("with recent as (select 1) select * from recent"));
    assert!(opens("update items set name = 'a'"));
    assert!(opens(
        "with gone as (delete from items returning *) select * from gone"
    ));
    assert!(opens("select pg_terminate_backend(42)"));
    assert!(opens("create table t (id int)"));
    assert!(opens("call refresh_totals()"));
    assert!(!opens("commit"));
}

#[tokio::test]
async fn without_manual_commit_statements_open_no_transaction() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;

    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();

    assert!(!fx.transaction(&session_id).open);
}

#[tokio::test]
async fn a_begin_the_user_runs_shows_as_an_open_transaction() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;

    fx.run(&session_id, "BEGIN").await.unwrap();
    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();
    let state = fx.transaction(&session_id);

    assert!(!state.manual_commit && state.open);
    assert_eq!(state.statements, 2);
}

#[tokio::test]
async fn manual_commit_belongs_to_one_session_and_not_to_others_of_the_connection() {
    let fx = Fixture::new();
    let window = open_session(&fx).await;
    let agent = fx
        .pool
        .open_as(
            "c1",
            Some(Login {
                user: "agent".into(),
                secret_ref: None,
            }),
        )
        .await
        .unwrap();
    let beside = fx.pool.open_beside(&window).await.unwrap();
    fx.transaction_control
        .set_manual_commit(&window, true)
        .unwrap();

    fx.run(&agent, "update items set name = 'a'").await.unwrap();
    fx.run(&beside, "update items set name = 'a'")
        .await
        .unwrap();

    assert!(!fx.transaction(&agent).manual_commit);
    assert!(!fx.transaction(&agent).open);
    assert!(!fx.transaction(&beside).open);
}

#[tokio::test]
async fn grid_edits_in_manual_commit_mode_wait_in_the_transaction() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();

    let exclusive = fx
        .transaction_control
        .exclusive_for_changes(&session_id)
        .await
        .unwrap();
    assert!(exclusive.session.snapshot().in_transaction);
    drop(exclusive);
    fx.transaction_control
        .count_statements_of(&session_id, 2)
        .unwrap();

    assert_eq!(fx.transaction(&session_id).statements, 2);
}

#[tokio::test]
async fn work_with_a_transaction_of_its_own_is_refused_while_one_is_open() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    assert!(
        fx.transaction_control
            .exclusive_outside_transaction(&session_id)
            .await
            .is_ok()
    );
    fx.run(&session_id, "BEGIN").await.unwrap();

    let refused = fx
        .transaction_control
        .exclusive_outside_transaction(&session_id)
        .await;

    assert!(matches!(
        refused,
        Err(SessionError::Transaction(
            TransactionRefusal::TransactionOpen
        ))
    ));
}

#[tokio::test]
async fn a_schema_change_that_would_commit_the_transaction_waits_for_the_user() {
    let fx = Fixture::for_engine(EngineKind::MySql);
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();
    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();
    assert!(fx.transaction(&session_id).schema_changes_commit);

    let refused = fx.run(&session_id, "create table t (id int)").await;
    assert!(matches!(
        refused,
        Err(SessionError::Transaction(
            TransactionRefusal::ImplicitCommit
        ))
    ));
    assert_eq!(fx.transaction(&session_id).statements, 1, "nothing ran");

    fx.runner
        .run_allowing_implicit_commit(
            &session_id,
            "create table t (id int)",
            &[],
            None,
            Arc::new(RecordingSink::default()),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_schema_change_runs_inside_the_transaction_where_the_engine_keeps_it_open() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();
    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();

    fx.run(&session_id, "create table t (id int)")
        .await
        .unwrap();

    assert!(!fx.transaction(&session_id).schema_changes_commit);
    assert_eq!(fx.transaction(&session_id).statements, 2);
}

#[tokio::test]
async fn a_reconnect_that_loses_the_transaction_clears_its_count() {
    let fx = Fixture::new();
    let session_id = open_session(&fx).await;
    fx.transaction_control
        .set_manual_commit(&session_id, true)
        .unwrap();
    fx.run(&session_id, "update items set name = 'a'")
        .await
        .unwrap();
    fx.server.kill_connections();

    fx.catalog.schema(&session_id).await.unwrap();
    let state = fx.transaction(&session_id);

    assert!(!state.open);
    assert_eq!(state.statements, 0);
    assert!(state.manual_commit, "the mode outlives the connection");
}
