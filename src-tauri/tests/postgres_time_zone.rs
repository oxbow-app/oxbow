//! Zoned timestamps in the session's time zone, against a real PostgreSQL on `localhost:54329` (user, password
//! and database `oxbow`). Every test is `#[ignore]`d so a plain `cargo test` reports them as ignored; with the
//! server running, run them with:
//!
//! `cargo test --all-features --test postgres_time_zone -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::domain::{Cell, ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::drivers::{Connector, Session};

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-postgres-zone".into(),
        name: "Integration PostgreSQL".into(),
        engine: EngineKind::Postgres,
        host: "localhost".into(),
        port: 54329,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

async fn connect() -> Box<dyn Session> {
    PostgresConnector::new()
        .connect(&config(), Some("oxbow"))
        .await
        .expect("the integration database is reachable")
}

/// Runs a statement; returns its rows and the `time_zone` of its summary.
async fn run(session: &dyn Session, sql: &str) -> (Vec<Vec<Cell>>, Option<String>) {
    let sink = RecordingSink::default();
    let summary = session
        .execute(sql, &[], &sink)
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
    let rows = sink
        .events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect();
    (rows, summary.time_zone)
}

fn zoned(text: &str) -> Cell {
    Cell::TimestampTz(text.into())
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn timestamptz_is_shown_in_the_session_zone_with_its_offset() {
    let session = connect().await;
    run(
        session.as_ref(),
        "SET TIME ZONE 'America/Argentina/Buenos_Aires'",
    )
    .await;

    let (rows, time_zone) = run(
        session.as_ref(),
        "SELECT '2026-10-21 04:56:09.5+00'::timestamptz, \
         '2026-10-21 04:56:09+00'::timestamptz::timestamp, \
         array['2026-10-21 04:56:09+00'::timestamptz]",
    )
    .await;

    assert_eq!(
        rows,
        [[
            zoned("2026-10-21T01:56:09.5-03:00"),
            // A plain timestamp keeps the wall clock the server converted, with no offset.
            Cell::Timestamp("2026-10-21T01:56:09".into()),
            Cell::Array(vec![zoned("2026-10-21T01:56:09-03:00")]),
        ]]
    );
    assert_eq!(time_zone.as_deref(), Some("America/Argentina/Buenos_Aires"));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_offset_is_right_for_each_value_across_daylight_saving_time() {
    let session = connect().await;
    run(session.as_ref(), "SET TIME ZONE 'America/New_York'").await;

    let (rows, _) = run(
        session.as_ref(),
        "SELECT * FROM (VALUES \
           (1, '2026-01-15 12:00:00+00'::timestamptz), \
           (2, '2026-07-15 12:00:00+00'::timestamptz), \
           (3, '2026-03-08 06:59:59+00'::timestamptz), \
           (4, '2026-03-08 07:00:00+00'::timestamptz), \
           (5, '2026-11-01 05:59:59+00'::timestamptz), \
           (6, '2026-11-01 06:00:00+00'::timestamptz)) v ORDER BY 1",
    )
    .await;

    let shown: Vec<&Cell> = rows.iter().map(|row| &row[1]).collect();
    assert_eq!(
        shown,
        [
            &zoned("2026-01-15T07:00:00-05:00"),
            &zoned("2026-07-15T08:00:00-04:00"),
            &zoned("2026-03-08T01:59:59-05:00"),
            &zoned("2026-03-08T03:00:00-04:00"),
            &zoned("2026-11-01T01:59:59-04:00"),
            &zoned("2026-11-01T01:00:00-05:00"),
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_half_hour_zone_and_a_posix_zone_are_shown_with_their_offsets() {
    let session = connect().await;

    let (_, time_zone) = run(session.as_ref(), "SET TIME ZONE 'Asia/Kolkata'").await;
    let (rows, _) = run(
        session.as_ref(),
        "SELECT '2026-10-21 04:56:09+00'::timestamptz",
    )
    .await;
    assert_eq!(rows, [[zoned("2026-10-21T10:26:09+05:30")]]);
    assert_eq!(time_zone.as_deref(), Some("Asia/Kolkata"));

    // PostgreSQL reports a numeric `SET TIME ZONE` as a POSIX rule (`<-03:30>+03:30`); the label says what the
    // server said.
    let (_, time_zone) = run(
        session.as_ref(),
        "SET TIME ZONE INTERVAL '-03:30' HOUR TO MINUTE",
    )
    .await;
    let (rows, _) = run(
        session.as_ref(),
        "SELECT '2026-10-21 04:56:09+00'::timestamptz",
    )
    .await;
    assert_eq!(rows, [[zoned("2026-10-21T01:26:09-03:30")]]);
    assert!(
        time_zone
            .as_deref()
            .is_some_and(|zone| zone.contains("03:30") && !zone.contains("unrecognized")),
        "{time_zone:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn the_session_reports_its_zone_before_any_statement_and_after_each_change() {
    let session = connect().await;
    let initial = session.time_zone().expect("PostgreSQL has a session zone");
    assert!(!initial.contains("unrecognized"), "{initial}");

    let (_, after_set) = run(session.as_ref(), "set time zone 'Asia/Tokyo'").await;
    assert_eq!(after_set.as_deref(), Some("Asia/Tokyo"));
    assert_eq!(session.time_zone().as_deref(), Some("Asia/Tokyo"));

    // A leading comment does not hide the keyword.
    let (_, after_comment) = run(
        session.as_ref(),
        "/* zone */ -- again\nSET TIME ZONE 'Europe/Paris'",
    )
    .await;
    assert_eq!(after_comment.as_deref(), Some("Europe/Paris"));

    let (_, after_reset) = run(session.as_ref(), "RESET TIME ZONE").await;
    assert_eq!(after_reset.as_deref(), Some(initial.as_str()));

    // `SET LOCAL` lasts until the transaction ends, so the zone is read again at COMMIT and at ROLLBACK.
    run(session.as_ref(), "BEGIN").await;
    let (_, inside) = run(session.as_ref(), "SET LOCAL TIME ZONE 'Asia/Tokyo'").await;
    assert_eq!(inside.as_deref(), Some("Asia/Tokyo"));
    let (_, after_commit) = run(session.as_ref(), "COMMIT").await;
    assert_eq!(after_commit.as_deref(), Some(initial.as_str()));

    run(session.as_ref(), "BEGIN").await;
    run(session.as_ref(), "SET LOCAL TIME ZONE 'Asia/Tokyo'").await;
    let (_, after_rollback) = run(session.as_ref(), "ROLLBACK").await;
    assert_eq!(after_rollback.as_deref(), Some(initial.as_str()));
}

#[tokio::test]
#[ignore = "needs PostgreSQL on localhost:54329 (docker compose)"]
async fn a_function_that_changes_the_zone_is_a_known_gap() {
    let session = connect().await;
    let (_, before) = run(session.as_ref(), "SELECT 1").await;

    run(
        session.as_ref(),
        "SELECT set_config('TimeZone', 'Asia/Tokyo', false)",
    )
    .await;
    let (rows, after) = run(
        session.as_ref(),
        "SELECT '2026-10-21 04:56:09+00'::timestamptz",
    )
    .await;

    // Only the statements named in the docs refresh the zone, so the label and the offsets stay on the old
    // zone. The value is still a correct instant: PostgreSQL sends UTC and the driver renders it.
    assert_eq!(after, before);
    assert!(matches!(&rows[0][0], Cell::TimestampTz(_)));
}
