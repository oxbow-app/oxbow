//! Pages and buffered results against a real MySQL on `localhost:33069` (user, password and database
//! `oxbow`): the capped run (the driver stops at the cap, then the session runs a normal statement and gets
//! every row, repeatedly, to catch a late cancel) and `browse_table` pages. Run with the server up:
//!
//! `cargo test --all-features --test mysql_paging -- --ignored`

#![cfg(feature = "contract-tests")]

mod mysql_target;

mod keyset_support;

use oxbow_lib::domain::{
    Cell, ConnectionConfig, DriverError, EngineKind, SortDirection, SortKey, TableView, TlsMode,
};
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::drivers::{Connector, Session};
use std::sync::Arc;
use std::time::Duration;

use oxbow_lib::domain::QuerySummary;
use oxbow_lib::sessions::{
    BufferCharge, BufferingSink, CursorCommand, CursorRemote, CursorState, MemoryBudget,
    PageRequest, TableTarget, browse_table, execute_buffered,
};
use tokio::task::JoinHandle;

const PASSWORD: &str = "oxbow";

fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "it-paging".into(),
        name: "Integration paging".into(),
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
        .connect(&config(), Some(PASSWORD))
        .await
        .expect("the integration database is reachable")
}

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

fn ids(sink: &RecordingSink) -> Vec<i64> {
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .map(|row| match row[0] {
            Cell::Int(id) => id,
            ref other => panic!("ids are ints, got {other:?}"),
        })
        .collect()
}

/// More rows than the cap used below, and than one batch.
const BIG_SQL: &str = "WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) SELECT a.n + 10 * b.n + 100 * c.n + 1000 * e.n AS n FROM d a, d b, d c, d e";
const BIG_ROWS: u64 = 10000;

/// A buffered run as a test starts it: its sink, the remote that steers it and the statement's task.
type StartedRun = (
    Arc<BufferingSink>,
    CursorRemote,
    JoinHandle<(Result<QuerySummary, DriverError>, ())>,
);

/// A buffered run of `sql` that pauses after `cap` rows, as the editor starts one: its sink, the remote
/// that steers it and the statement's task.
fn start(
    session: &Arc<dyn Session>,
    sql: &str,
    cap: usize,
    first_page: Arc<RecordingSink>,
) -> StartedRun {
    let (sink, remote) = BufferingSink::new(
        first_page,
        BufferCharge::new(Arc::new(MemoryBudget::default())),
        Arc::new(|_| {}),
        cap,
        None,
        Duration::from_secs(60),
    );
    let task = tokio::spawn(execute_buffered(
        Arc::clone(session),
        sql.to_owned(),
        Vec::new(),
        None,
        Arc::clone(&sink),
        (),
    ));
    (sink, remote, task)
}

fn fetch(rows: Option<u64>) -> CursorCommand {
    CursorCommand::Fetch {
        rows,
        progress: Arc::new(|_| {}),
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_run_paused_at_the_cap_and_closed_stops_and_the_next_statement_gets_every_row() {
    let session: Arc<dyn Session> = Arc::from(connect().await);
    for round in 0..20 {
        let first_page = Arc::new(RecordingSink::default());
        let (sink, mut remote, task) = start(&session, BIG_SQL, 600, Arc::clone(&first_page));

        assert_eq!(
            remote.settled(0).await,
            CursorState::Paused(1),
            "round {round}"
        );
        assert_eq!(sink.take_rows().len(), 600, "round {round}");
        assert_eq!(
            ids(&first_page).len(),
            100,
            "only the first page is sent on"
        );
        remote.send(CursorCommand::Close);
        let (summary, ()) = task.await.unwrap();
        assert!(summary.unwrap().stopped_early, "round {round}");

        let all = RecordingSink::default();
        let summary = session
            .execute(BIG_SQL, &[], &all)
            .await
            .unwrap_or_else(|error| panic!("round {round}: the next statement failed: {error:?}"));
        assert_eq!(summary.rows_returned, BIG_ROWS, "round {round}");
        assert!(!summary.stopped_early);
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn fetching_more_reads_on_from_the_same_run_to_its_end() {
    let session: Arc<dyn Session> = Arc::from(connect().await);
    let (sink, mut remote, task) = start(&session, BIG_SQL, 600, Arc::default());
    assert_eq!(remote.settled(0).await, CursorState::Paused(1));
    let mut rows = sink.take_rows();

    remote.send(fetch(Some(1000)));
    assert_eq!(remote.settled(1).await, CursorState::Paused(2));
    rows.extend(sink.take_rows());
    assert_eq!(rows.len(), 1600);
    remote.send(fetch(None));
    assert_eq!(remote.settled(2).await, CursorState::Finished);
    rows.extend(sink.take_rows());

    let (summary, ()) = task.await.unwrap();
    assert!(!summary.unwrap().stopped_early);
    assert_eq!(rows.len() as u64, BIG_ROWS);
    let mut seen: Vec<String> = rows.iter().map(|row| format!("{:?}", row[0])).collect();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len() as u64, BIG_ROWS, "every row once");
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_result_exactly_at_the_cap_ends_without_pausing() {
    let session: Arc<dyn Session> = Arc::from(connect().await);
    let cap = usize::try_from(BIG_ROWS).unwrap();
    let (sink, mut remote, task) = start(&session, BIG_SQL, cap, Arc::default());

    assert_eq!(remote.settled(0).await, CursorState::Finished);
    let (summary, ()) = task.await.unwrap();
    assert!(!summary.unwrap().stopped_early);
    assert_eq!(sink.take_rows().len(), cap);
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn browse_table_pages_in_primary_key_order_and_the_last_page_has_no_more() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "drop table if exists it_paging_rows").await;
    run(
        session,
        "create table it_paging_rows (id bigint primary key, label text)",
    )
    .await;
    run(session, "insert into it_paging_rows (id, label) WITH d(n) AS (SELECT 0 UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9) select 250 - (a.n + 10 * b.n + 100 * c.n), 'row' from d a, d b, d c where a.n + 10 * b.n + 100 * c.n < 250").await;

    let mut seen = Vec::new();
    for (offset, expected_len, has_more) in [(0, 100, true), (100, 100, true), (200, 50, false)] {
        let sink = RecordingSink::default();
        let result = browse_table(
            session,
            EngineKind::MySql,
            TableTarget {
                schema: "oxbow",
                table: "it_paging_rows",
                view: &TableView::default(),
            },
            PageRequest {
                offset,
                page_size: None,
                cursor: None,
            },
            &sink,
        )
        .await
        .expect("the page loads");
        assert_eq!(
            result.summary.rows_returned, expected_len,
            "offset {offset}"
        );
        assert_eq!(result.has_more, has_more, "offset {offset}");
        assert_eq!(result.offset, offset);
        assert!(result.stable_order);
        assert_eq!(result.key_columns, ["id"]);
        assert!(result.editable);
        let keys: Vec<(String, bool)> = sink
            .events()
            .into_iter()
            .flat_map(|event| match event {
                SinkEvent::Columns(columns) => columns
                    .into_iter()
                    .map(|column| (column.name, column.is_primary_key))
                    .collect(),
                SinkEvent::Rows(_) => Vec::new(),
            })
            .collect();
        assert_eq!(keys, [("id".to_owned(), true), ("label".to_owned(), false)]);
        seen.extend(ids(&sink));
    }
    assert_eq!(
        seen,
        (1..=250).collect::<Vec<i64>>(),
        "inserted in reverse, read in key order"
    );

    let small = RecordingSink::default();
    let result = browse_table(
        session,
        EngineKind::MySql,
        TableTarget {
            schema: "oxbow",
            table: "it_paging_rows",
            view: &TableView::default(),
        },
        PageRequest {
            offset: 10,
            page_size: Some(25),
            cursor: None,
        },
        &small,
    )
    .await
    .unwrap();
    assert_eq!(ids(&small), (11..=35).collect::<Vec<i64>>());
    assert!(result.has_more);
    assert_eq!(result.page_size, 25);

    // The next statement is not hit by the page's early stop.
    let all = RecordingSink::default();
    let summary = session
        .execute("select id from oxbow.it_paging_rows", &[], &all)
        .await
        .unwrap();
    assert_eq!(summary.rows_returned, 250);

    run(session, "drop table if exists it_paging_rows").await;
}

/// The rows `it_view_rows` holds: ids 1 to 30, `Group` = id % 3, and every fifth labelled `skip`.
fn expected_view_ids() -> Vec<i64> {
    let mut ids: Vec<i64> = (1..=30).filter(|n| n % 5 != 0).collect();
    ids.sort_by_key(|n| (-(n % 3), *n));
    ids
}

fn group_desc_view(filter: &str) -> TableView {
    TableView {
        sort: vec![SortKey {
            column: "Group".into(),
            direction: SortDirection::Desc,
        }],
        filter: Some(filter.into()),
    }
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn browse_table_sorts_by_a_quoted_column_and_filters_across_pages() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "drop table if exists it_view_rows").await;
    run(
        session,
        "create table it_view_rows (id bigint primary key, `Group` int not null, label text)",
    )
    .await;
    run(session, "insert into it_view_rows with recursive s(n) as (select 1 union all select n + 1 from s where n < 30) select n, n % 3, if(n % 5 = 0, 'skip', 'keep') from s").await;
    // `Group` is a reserved word in both engines, so it only works quoted; the trailing comment must not
    // swallow the ORDER BY and LIMIT that follow the filter.
    let view = group_desc_view("label <> 'skip' -- kept rows only");

    let mut seen = Vec::new();
    for (offset, expected_len, has_more) in [(0, 10, true), (10, 10, true), (20, 4, false)] {
        let sink = RecordingSink::default();
        let result = browse_table(
            session,
            EngineKind::MySql,
            TableTarget {
                schema: "oxbow",
                table: "it_view_rows",
                view: &view,
            },
            PageRequest {
                offset,
                page_size: Some(10),
                cursor: None,
            },
            &sink,
        )
        .await
        .expect("the page loads");
        assert_eq!(
            result.summary.rows_returned, expected_len,
            "offset {offset}"
        );
        assert_eq!(result.has_more, has_more, "offset {offset}");
        assert!(result.stable_order);
        seen.extend(ids(&sink));
    }
    assert_eq!(seen, expected_view_ids());

    run(session, "drop table if exists it_view_rows").await;
}

#[tokio::test]
#[ignore = "needs MySQL on localhost:33069 (docker compose)"]
async fn a_bad_filter_is_a_query_error_and_the_session_keeps_working() {
    let session = connect().await;
    let session = session.as_ref();
    run(session, "drop table if exists it_view_errors").await;
    run(
        session,
        "create table it_view_errors (id bigint primary key)",
    )
    .await;

    for (filter, from_server) in [
        ("no_such_column = 1", true),
        ("1 = 1; drop table it_view_errors", false),
        ("id = 1 /* never closed", false),
    ] {
        let result = browse_table(
            session,
            EngineKind::MySql,
            TableTarget {
                schema: "oxbow",
                table: "it_view_errors",
                view: &TableView {
                    sort: Vec::new(),
                    filter: Some(filter.into()),
                },
            },
            PageRequest {
                offset: 0,
                page_size: None,
                cursor: None,
            },
            &RecordingSink::default(),
        )
        .await;
        let Err(DriverError::Query { code, .. }) = result else {
            panic!("{filter}: expected a query error, got {result:?}");
        };
        assert_eq!(code.is_some(), from_server, "{filter}");
    }
    // The table survived and the session still runs statements.
    run(session, "select id from it_view_errors").await;

    run(session, "drop table if exists it_view_errors").await;
}

#[tokio::test]
#[ignore = "needs the integration database"]
async fn pages_read_by_key_match_the_offset_pages() {
    let session = connect().await;
    keyset_support::create_table(&*session).await;

    keyset_support::check_keyset_pages(&*session, mysql_target::engine(), "oxbow").await;
    keyset_support::check_short_page_before(&*session, mysql_target::engine(), "oxbow").await;
    keyset_support::check_short_last_page(&*session, mysql_target::engine(), "oxbow").await;

    run(&*session, "DROP TABLE keyset_items").await;
}
