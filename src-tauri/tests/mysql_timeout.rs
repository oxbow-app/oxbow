//! The query timeout against the compose MySQL: `max_execution_time` stops a `SELECT` on the server, a timer
//! kills any other statement, and both report "timed out" (not "cancelled"). Run with:
//!
//! `cargo test --all-features --test mysql_timeout -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

use std::time::{Duration, Instant};

use oxbow_lib::domain::{Cell, ConnectionConfig, DriverError, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};

const ONE_SECOND: Option<Duration> = Some(Duration::from_secs(1));

const DIGITS: &str = "WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 \
     UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9)";

const BUSY_SELECT: &str = "SELECT COUNT(*) FROM d a, d b, d c, d e, d f, d g, d h, d i, d j, d k";

async fn connect() -> Box<dyn Session> {
    let config = ConnectionConfig {
        id: "it-mysql-timeout".into(),
        name: "Integration MySQL timeout".into(),
        engine: mysql_target::engine(),
        host: "localhost".into(),
        port: mysql_target::port(),
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    };
    mysql_target::connector()
        .connect(&config, Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

async fn first_value(session: &dyn Session, sql: &str) -> Cell {
    let sink = RecordingSink::default();
    session.execute(sql, &[], &sink).await.expect("it runs");
    sink.events()
        .into_iter()
        .find_map(|event| match event {
            SinkEvent::Rows(rows) => Some(rows[0][0].clone()),
            SinkEvent::Columns(_) => None,
        })
        .expect("one row")
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_select_past_the_timeout_is_stopped_and_reported_as_timed_out() {
    let session = connect().await;
    let started = Instant::now();

    let result = session
        .execute_with_timeout(
            &format!("{DIGITS} {BUSY_SELECT}"),
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await;

    assert_eq!(result.err(), Some(DriverError::TimedOut { seconds: 1 }));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_slow_statement_that_is_not_a_select_is_killed_by_the_timer() {
    let session = connect().await;
    let sink = RecordingSink::default();
    session
        .execute("CREATE TEMPORARY TABLE slow_rows (n INT)", &[], &sink)
        .await
        .unwrap();
    let started = Instant::now();

    // `max_execution_time` ignores `INSERT ... SELECT`: only the timer can stop it.
    let result = session
        .execute_with_timeout(
            &format!(
                "INSERT INTO slow_rows {DIGITS} SELECT a.n FROM d a, d b, d c, d e, d f, d g, d h, d i, d j"
            ),
            &[],
            &sink,
            ONE_SECOND,
        )
        .await;

    assert_eq!(result.err(), Some(DriverError::TimedOut { seconds: 1 }));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        first_value(session.as_ref(), "SELECT COUNT(*) FROM slow_rows").await,
        Cell::Int(0),
        "the killed statement rolled back"
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_limit_is_gone_after_the_statement() {
    let session = connect().await;
    let _ = session
        .execute_with_timeout(
            &format!("{DIGITS} {BUSY_SELECT}"),
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await;

    let setting = first_value(
        session.as_ref(),
        &format!("SELECT CAST(@@session.{} AS SIGNED)", limit_variable()),
    )
    .await;

    assert_eq!(setting, Cell::Int(0));
}

/// The server's statement limit: MySQL's `max_execution_time` (milliseconds, `SELECT` only) or MariaDB's
/// `max_statement_time` (seconds, every statement).
fn limit_variable() -> &'static str {
    mysql_target::pick("max_execution_time", "max_statement_time")
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_server_holds_the_limit_while_the_statement_runs() {
    let session = connect().await;
    let sink = RecordingSink::default();

    session
        .execute_with_timeout(
            &format!("SELECT CAST(@@session.{} AS SIGNED)", limit_variable()),
            &[],
            &sink,
            Some(Duration::from_secs(5)),
        )
        .await
        .expect("it runs");

    let limit = sink.events().into_iter().find_map(|event| match event {
        SinkEvent::Rows(rows) => Some(rows[0][0].clone()),
        SinkEvent::Columns(_) => None,
    });
    assert_eq!(limit, Some(Cell::Int(mysql_target::pick(5000, 5))));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_cancel_under_a_timeout_stays_a_cancel() {
    let session = connect().await;
    let sink = RecordingSink::default();
    let busy = format!("{DIGITS} {BUSY_SELECT}");

    let (result, cancelled) = tokio::join!(
        session.execute_with_timeout(&busy, &[], &sink, Some(Duration::from_secs(30))),
        async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            session.cancel().await
        }
    );

    cancelled.unwrap();
    assert_eq!(result.err(), Some(DriverError::Cancelled));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_statement_inside_the_timeout_runs_normally_and_keeps_its_warnings() {
    let session = connect().await;

    let summary = session
        .execute_with_timeout(
            "SELECT CAST('abc' AS SIGNED)",
            &[],
            &RecordingSink::default(),
            ONE_SECOND,
        )
        .await
        .unwrap();

    assert_eq!(summary.rows_returned, 1);
    assert!(
        !summary.messages.is_empty(),
        "the warning survives the timeout bookkeeping"
    );
}
