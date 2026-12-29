//! Shared by each engine's paging tests: pages read by key (`KeysetCursor`) must be exactly the pages an OFFSET
//! reads, forwards and backwards and the last page read from the end, with a composite text and integer key, a
//! sort column with ties, a filter, and a nullable sort column (which pages by OFFSET instead).

use oxbow_lib::domain::{Cell, EngineKind, Row, SortDirection, SortKey, TableView};
use oxbow_lib::drivers::Session;
use oxbow_lib::drivers::contract::{RecordingSink, SinkEvent};
use oxbow_lib::sessions::{BrowseResult, KeysetCursor, PageRequest, TableTarget, browse_table};

const TABLE: &str = "keyset_items";
const ROWS: usize = 237;
const PAGE: u64 = 25;

async fn run(session: &dyn Session, sql: &str) {
    session
        .execute(sql, &[], &RecordingSink::default())
        .await
        .unwrap_or_else(|error| panic!("{sql} failed: {error:?}"));
}

/// Creates the table: `(grp, id)` is the key, `total` has ties and is NOT NULL, `note` may be NULL. One id
/// holds a quote, so the bound key must not be written into the SQL.
pub async fn create_table(session: &dyn Session) {
    run(session, &format!("DROP TABLE IF EXISTS {TABLE}")).await;
    run(
        session,
        &format!(
            "CREATE TABLE {TABLE} (grp INT NOT NULL, id VARCHAR(20) NOT NULL, total INT NOT NULL, \
             note VARCHAR(20) NULL, PRIMARY KEY (grp, id))"
        ),
    )
    .await;
    let values: Vec<String> = (0..ROWS)
        .map(|i| {
            let id = if i == 10 {
                "o''neil".to_owned()
            } else {
                format!("k{i:03}")
            };
            let note = if i % 5 == 0 {
                "NULL".to_owned()
            } else {
                format!("'n{}'", i % 3)
            };
            format!("({}, '{id}', {}, {note})", i % 4, i % 7)
        })
        .collect();
    run(
        session,
        &format!(
            "INSERT INTO {TABLE} (grp, id, total, note) VALUES {}",
            values.join(", ")
        ),
    )
    .await;
}

fn page_rows(sink: &RecordingSink) -> Vec<Row> {
    sink.events()
        .into_iter()
        .flat_map(|event| match event {
            SinkEvent::Rows(rows) => rows,
            SinkEvent::Columns(_) => Vec::new(),
        })
        .collect()
}

async fn page(
    session: &dyn Session,
    engine: EngineKind,
    target: TableTarget<'_>,
    offset: u64,
    cursor: Option<&KeysetCursor>,
) -> (Vec<Row>, BrowseResult) {
    let sink = RecordingSink::default();
    let result = browse_table(
        session,
        engine,
        target,
        PageRequest {
            offset,
            page_size: Some(PAGE),
            cursor,
        },
        &sink,
    )
    .await
    .unwrap_or_else(|error| panic!("page at {offset} failed: {error:?}"));
    (page_rows(&sink), result)
}

fn view(sort: &[(&str, SortDirection)], filter: Option<&str>) -> TableView {
    TableView {
        sort: sort
            .iter()
            .map(|(column, direction)| SortKey {
                column: (*column).into(),
                direction: *direction,
            })
            .collect(),
        filter: filter.map(Into::into),
    }
}

/// Walks one view forwards by key, jumps to its last page from the end, walks back from there by key, and
/// checks every page against the OFFSET page. Returns whether the pages carried keys (the view could be paged
/// by key).
async fn check_view(
    session: &dyn Session,
    engine: EngineKind,
    schema: &str,
    view: &TableView,
) -> bool {
    let target = TableTarget {
        schema,
        table: TABLE,
        view,
    };
    let mut by_offset = Vec::new();
    let mut offset = 0;
    loop {
        let (rows, result) = page(session, engine, target, offset, None).await;
        by_offset.push(rows);
        if !result.has_more {
            break;
        }
        offset += PAGE;
    }

    let (rows, mut shown) = page(session, engine, target, 0, None).await;
    let keyed = shown.last_key.is_some();
    let mut forwards = vec![rows];
    while shown.has_more {
        let cursor = shown
            .last_key
            .clone()
            .map(|key| KeysetCursor::After { key });
        let (rows, result) = page(
            session,
            engine,
            target,
            shown.offset + PAGE,
            cursor.as_ref(),
        )
        .await;
        forwards.push(rows);
        shown = result;
    }
    assert_eq!(forwards, by_offset, "forwards by key, {view:?}");

    // What an exact count gives the last page: the rest after the full pages before it.
    let total: u64 = by_offset.iter().map(|rows| rows.len() as u64).sum();
    let last_offset = (by_offset.len() as u64 - 1) * PAGE;
    let cursor = KeysetCursor::Last {
        rows: total - last_offset,
    };
    let (rows, last) = page(session, engine, target, last_offset, Some(&cursor)).await;
    assert_eq!(Some(&rows), by_offset.last(), "last page by key, {view:?}");
    assert_eq!(last.offset, last_offset);
    assert!(!last.has_more);
    assert_eq!(last.first_key.is_some(), keyed);
    shown = last;

    let mut backwards = Vec::new();
    while shown.offset > 0 {
        let cursor = shown
            .first_key
            .clone()
            .map(|key| KeysetCursor::Before { key });
        let (rows, result) = page(
            session,
            engine,
            target,
            shown.offset - PAGE,
            cursor.as_ref(),
        )
        .await;
        assert_eq!(result.offset, shown.offset - PAGE);
        assert!(result.has_more);
        backwards.push(rows);
        shown = result;
    }
    backwards.reverse();
    assert_eq!(
        backwards,
        by_offset[..by_offset.len() - 1],
        "backwards by key, {view:?}"
    );
    keyed
}

/// Every view checked on `engine`, against the table [`create_table`] made in `schema`.
pub async fn check_keyset_pages(session: &dyn Session, engine: EngineKind, schema: &str) {
    assert!(check_view(session, engine, schema, &view(&[], None)).await);
    assert!(
        check_view(
            session,
            engine,
            schema,
            &view(&[("total", SortDirection::Desc)], Some("grp <> 2")),
        )
        .await
    );
    assert!(
        check_view(
            session,
            engine,
            schema,
            &view(
                &[("id", SortDirection::Desc), ("grp", SortDirection::Asc)],
                None
            ),
        )
        .await
    );
    // A nullable sort column pages by OFFSET, and its pages carry no keys.
    assert!(
        !check_view(
            session,
            engine,
            schema,
            &view(&[("note", SortDirection::Asc)], None),
        )
        .await
    );
}

/// A last page asked for with more rows than the view holds (it shrank since it was counted) is all of it, at 0.
pub async fn check_short_last_page(session: &dyn Session, engine: EngineKind, schema: &str) {
    let view = view(&[], Some("total = 3 AND grp = 1"));
    let target = TableTarget {
        schema,
        table: TABLE,
        view: &view,
    };
    let (every, _) = page(session, engine, target, 0, None).await;
    assert!(every.len() < PAGE as usize);

    let (rows, result) = page(
        session,
        engine,
        target,
        PAGE * 3,
        Some(&KeysetCursor::Last { rows: PAGE }),
    )
    .await;

    assert_eq!(result.offset, 0);
    assert_eq!(rows, every);
}

/// A page read back from a key with fewer rows before it than a page (the rows shifted since) is the first page.
pub async fn check_short_page_before(session: &dyn Session, engine: EngineKind, schema: &str) {
    let view = view(&[], None);
    let target = TableTarget {
        schema,
        table: TABLE,
        view: &view,
    };
    let (first, _) = page(session, engine, target, 0, None).await;
    // The key of the first page's third row, (grp, id): only two rows come before it.
    let key: Vec<Cell> = first[2][..2].to_vec();

    let (rows, result) = page(
        session,
        engine,
        target,
        PAGE,
        Some(&KeysetCursor::Before { key }),
    )
    .await;

    assert_eq!(result.offset, 0);
    assert_eq!(rows, first);
}
