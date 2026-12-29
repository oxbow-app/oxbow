//! Zoned timestamps in the session's time zone, against a real MySQL on `localhost:33069` (user, password and
//! database `oxbow`). Every test is `#[ignore]`d so a plain `cargo test` reports them as ignored; with the
//! server running, run them with:
//!
//! `cargo test --all-features --test mysql_time_zone -- --ignored`
//!
//! The compose server runs on UTC (`@@system_time_zone`) and has the tz tables loaded, so named zones work.

#![cfg(feature = "contract-tests")]

mod mysql_target;

use oxbow_lib::domain::{Cell, ConnectionConfig, TlsMode};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-mysql-zone".into(),
        name: "Integration MySQL".into(),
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
    }
}

async fn connect() -> Box<dyn Session> {
    mysql_target::connector()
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

/// A temporary table with `2026-10-21 04:56:09.5` UTC as a `TIMESTAMP` and as a `DATETIME`.
async fn table_with_an_instant(session: &dyn Session) {
    run(session, "SET time_zone = '+00:00'").await;
    run(
        session,
        "CREATE TEMPORARY TABLE it_zoned (t TIMESTAMP(3) NULL, d DATETIME(3) NULL)",
    )
    .await;
    run(
        session,
        "INSERT INTO it_zoned VALUES ('2026-10-21 04:56:09.500', '2026-10-21 04:56:09.500')",
    )
    .await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn timestamp_columns_carry_the_session_offset_and_datetime_does_not() {
    let session = connect().await;
    table_with_an_instant(session.as_ref()).await;

    run(session.as_ref(), "SET time_zone = '+05:30'").await;
    let (rows, time_zone) = run(session.as_ref(), "SELECT t, d FROM it_zoned").await;

    assert_eq!(
        rows,
        [[
            zoned("2026-10-21T10:26:09.500+05:30"),
            Cell::Timestamp("2026-10-21T04:56:09.500".into()),
        ]]
    );
    assert_eq!(time_zone.as_deref(), Some("+05:30"));
    assert_eq!(session.time_zone().as_deref(), Some("+05:30"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_negative_offset_moves_the_timestamp_across_midnight() {
    let session = connect().await;
    table_with_an_instant(session.as_ref()).await;

    run(session.as_ref(), "SET time_zone = '-08:00'").await;
    let (rows, _) = run(session.as_ref(), "SELECT t FROM it_zoned").await;

    assert_eq!(rows, [[zoned("2026-10-20T20:56:09.500-08:00")]]);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn named_zones_follow_daylight_saving_time_per_value() {
    let session = connect().await;
    run(session.as_ref(), "SET time_zone = '+00:00'").await;
    run(
        session.as_ref(),
        "CREATE TEMPORARY TABLE it_dst (n INT, t TIMESTAMP NULL)",
    )
    .await;
    run(
        session.as_ref(),
        "INSERT INTO it_dst VALUES (1, '2026-01-15 12:00:00'), (2, '2026-07-15 12:00:00'), \
         (3, '2026-10-25 00:30:00'), (4, '2026-10-25 01:30:00'), (5, '2026-10-25 02:30:00')",
    )
    .await;

    run(session.as_ref(), "SET time_zone = 'Europe/Paris'").await;
    let (rows, time_zone) = run(session.as_ref(), "SELECT t FROM it_dst ORDER BY n").await;

    assert_eq!(time_zone.as_deref(), Some("Europe/Paris"));
    let shown: Vec<&Cell> = rows.iter().map(|row| &row[0]).collect();
    assert_eq!(
        shown,
        [
            &zoned("2026-01-15T13:00:00+01:00"),
            &zoned("2026-07-15T14:00:00+02:00"),
            &zoned("2026-10-25T02:30:00+02:00"),
            // 01:30 UTC is the second 02:30 in Paris (+01:00). MySQL sends the same reading as for the row
            // above, so the driver cannot tell them apart and gives both the first occurrence's offset.
            &zoned("2026-10-25T02:30:00+02:00"),
            &zoned("2026-10-25T03:30:00+01:00"),
        ]
    );
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn the_session_zone_is_read_when_it_opens_and_after_each_set() {
    let session = connect().await;
    // The compose server runs on UTC, so `SYSTEM` resolves to it.
    assert_eq!(session.time_zone().as_deref(), Some("UTC"));

    let (_, after_set) = run(session.as_ref(), "SET time_zone = '+05:30'").await;
    assert_eq!(after_set.as_deref(), Some("+05:30"));

    let (_, after_comment) = run(
        session.as_ref(),
        "/* zone */ SET @@session.time_zone = '-03:00'",
    )
    .await;
    assert_eq!(after_comment.as_deref(), Some("-03:00"));

    let (_, after_system) = run(session.as_ref(), "SET time_zone = 'SYSTEM'").await;
    assert_eq!(after_system.as_deref(), Some("UTC"));

    let (_, named) = run(session.as_ref(), "SET time_zone = 'Asia/Tokyo'").await;
    assert_eq!(named.as_deref(), Some("Asia/Tokyo"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_plain_select_reports_the_session_zone() {
    let session = connect().await;

    let (_, time_zone) = run(session.as_ref(), "SELECT 1").await;

    assert_eq!(time_zone.as_deref(), Some("UTC"));
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn zero_timestamps_do_not_panic_and_stay_text() {
    let session = connect().await;
    run(session.as_ref(), "SET SESSION sql_mode = ''").await;
    run(
        session.as_ref(),
        "CREATE TEMPORARY TABLE it_zero_ts (t TIMESTAMP NULL)",
    )
    .await;
    run(
        session.as_ref(),
        "INSERT INTO it_zero_ts VALUES ('0000-00-00 00:00:00')",
    )
    .await;
    run(session.as_ref(), "SET time_zone = '+05:30'").await;

    let (rows, _) = run(session.as_ref(), "SELECT t FROM it_zero_ts").await;

    assert_eq!(rows, [[Cell::Text("0000-00-00 00:00:00".into())]]);
}
