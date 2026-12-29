//! Browsing a table page by page, filtered by the tab's `WHERE` condition and ordered by its sort keys, then by
//! the primary key so pages do not shift. A page is `SELECT ... LIMIT 101 OFFSET n`, or, for the page next to
//! the one shown, read from that page's first or last order key without an `OFFSET`, and the last page read
//! backwards from the end of the order (see `keyset`).

use serde::Serialize;

use crate::dialects::engine_dialect;
use crate::domain::{
    Cell, ColumnMeta, DriverError, EngineKind, QuerySummary, Row, SortDirection, TableView,
};
use crate::drivers::{BatchSink, Session, SinkFlow};
use crate::sql::check_condition;

use super::keyset::{
    CollectedRows, KeyCapture, KeysetCursor, OrderColumn, after_key_condition, pages_by_key,
    reversed,
};
use super::row_window::{RowWindow, WindowSink, clamp_page_size};

/// What a browse page reports once its rows were streamed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseResult {
    #[serde(flatten)]
    pub summary: QuerySummary,
    pub has_more: bool,
    /// The page's first row, counted from 0. A page read backwards that reached the start of the table is
    /// the first page, at 0, whatever offset was asked for.
    pub offset: u64,
    pub page_size: u64,
    /// `false` when the table has no primary key: no `ORDER BY`, so pages may shift between requests.
    pub stable_order: bool,
    /// The primary key columns, in table order: what a grid edit needs to find its row.
    pub key_columns: Vec<String>,
    /// Whether the grid may edit this page: only with a primary key, since without one a row cannot be told
    /// apart from an identical one.
    pub editable: bool,
    /// The order key of the page's first row, to read the page before it by key; None when the view cannot
    /// be paged by key or the page is empty.
    pub first_key: Option<Vec<Cell>>,
    /// The order key of the page's last row, to read the page after it.
    pub last_key: Option<Vec<Cell>>,
}

/// The query for one page of a table view and whether it has a stable order. It asks for one row more than
/// `page_size` (already clamped), so the extra row tells `has_more`. `offset` and the limit are numbers
/// formatted here, never user text.
pub fn browse_sql(
    engine: EngineKind,
    schema: &str,
    table: &str,
    columns: &[ColumnMeta],
    view: &TableView,
    offset: u64,
    page_size: u64,
) -> Result<(String, bool), DriverError> {
    let (select, stable_order) = select_all_sql(engine, schema, table, columns, view)?;
    // PostgreSQL's OFFSET is a bigint.
    let offset = offset.min(i64::MAX.unsigned_abs());
    let sql = format!("{select} LIMIT {} OFFSET {offset}", page_size + 1);
    Ok((sql, stable_order))
}

/// Every row of a table view with no limit: what exporting a whole table runs, and the base of each page.
///
/// The filter goes inside `WHERE (` and `)` on lines of its own, so a trailing `--` comment ends at its line;
/// [`check_condition`] rejects one that would end the statement or leave a string, comment or parenthesis
/// open. The order is the user's sort keys, then the primary key columns not sorted yet, so pages never shift
/// while there is a key. The flag says whether the order is stable (the table has a primary key).
pub fn select_all_sql(
    engine: EngineKind,
    schema: &str,
    table: &str,
    columns: &[ColumnMeta],
    view: &TableView,
) -> Result<(String, bool), DriverError> {
    let parts = SelectParts::new(engine, schema, table, columns, view)?;
    let sql = format!(
        "{}{}{}",
        parts.from,
        parts.filter,
        order_by(engine, &parts.order)
    );
    Ok((sql, parts.stable))
}

/// The pieces of a table view's query, shared by the whole-table query and each page.
struct SelectParts {
    /// `SELECT * FROM schema.table`.
    from: String,
    /// ` WHERE (\n<condition>\n)`, or nothing without a filter.
    filter: String,
    /// The user's sort keys, then the key columns not sorted yet.
    order: Vec<OrderColumn>,
    /// Whether the table has a primary key, so the order never shifts.
    stable: bool,
}

impl SelectParts {
    fn new(
        engine: EngineKind,
        schema: &str,
        table: &str,
        columns: &[ColumnMeta],
        view: &TableView,
    ) -> Result<Self, DriverError> {
        let mut order: Vec<OrderColumn> = Vec::new();
        for key in &view.sort {
            let Some(column) = columns.iter().find(|column| column.name == key.column) else {
                return Err(view_error(format!(
                    "Cannot sort by \"{}\": the table has no such column.",
                    key.column
                )));
            };
            if order.iter().any(|ordered| ordered.name == column.name) {
                continue;
            }
            order.push(OrderColumn {
                name: column.name.clone(),
                direction: key.direction,
                explicit: true,
            });
        }
        let keys: Vec<&ColumnMeta> = columns
            .iter()
            .filter(|column| column.is_primary_key)
            .collect();
        for key in &keys {
            if !order.iter().any(|ordered| ordered.name == key.name) {
                order.push(OrderColumn {
                    name: key.name.clone(),
                    direction: SortDirection::Asc,
                    explicit: false,
                });
            }
        }
        Ok(Self {
            from: format!("SELECT * FROM {}", qualified_name(engine, schema, table)),
            filter: filter_clause(engine, view)?,
            order,
            stable: !keys.is_empty(),
        })
    }

    /// The last `rows` rows of the view, the last one first: the order reversed. `rows` is a number formatted
    /// here, never user text.
    fn last_rows_sql(&self, engine: EngineKind, rows: u64) -> String {
        format!(
            "{}{}{} LIMIT {rows}",
            self.from,
            self.filter,
            order_by(engine, &reversed(&self.order))
        )
    }

    /// The rows after `key` in `order` (the reversed order for the rows before it), the nearest first, and the
    /// values to bind. Asks for one row more than `page_size`, as an `OFFSET` page does.
    fn after_key_sql(
        &self,
        engine: EngineKind,
        order: &[OrderColumn],
        key: &[Cell],
        page_size: u64,
    ) -> Result<(String, Vec<Cell>), DriverError> {
        let mut params = Vec::new();
        let condition =
            after_key_condition(engine_dialect(engine).statements, order, key, &mut params)?;
        let filter = if self.filter.is_empty() {
            format!(" WHERE {condition}")
        } else {
            format!("{} AND ({condition})", self.filter)
        };
        let sql = format!(
            "{}{filter}{} LIMIT {}",
            self.from,
            order_by(engine, order),
            page_size + 1
        );
        Ok((sql, params))
    }
}

/// ` ORDER BY a DESC, b`, or nothing for an empty order.
fn order_by(engine: EngineKind, order: &[OrderColumn]) -> String {
    if order.is_empty() {
        return String::new();
    }
    let dialect = engine_dialect(engine).statements;
    let columns: Vec<String> = order
        .iter()
        .map(|ordered| {
            let name = dialect.quote_identifier(&ordered.name);
            if !ordered.explicit {
                return name;
            }
            match ordered.direction {
                SortDirection::Asc => format!("{name} ASC"),
                SortDirection::Desc => format!("{name} DESC"),
            }
        })
        .collect();
    format!(" ORDER BY {}", columns.join(", "))
}

/// `schema.table`, each part quoted for `engine`.
pub(super) fn qualified_name(engine: EngineKind, schema: &str, table: &str) -> String {
    let dialect = engine_dialect(engine).statements;
    format!(
        "{}.{}",
        dialect.quote_identifier(schema),
        dialect.quote_identifier(table)
    )
}

/// The view's filter as ` WHERE (\n<condition>\n)`, or nothing without one (see [`select_all_sql`]). A row
/// count uses the same clause, so it counts exactly the rows the pages show.
pub(super) fn filter_clause(engine: EngineKind, view: &TableView) -> Result<String, DriverError> {
    match view.filter.as_deref().map(str::trim) {
        None | Some("") => Ok(String::new()),
        Some(condition) => {
            check_condition(engine, condition).map_err(|issue| view_error(issue.to_string()))?;
            Ok(format!(" WHERE (\n{condition}\n)"))
        }
    }
}

/// A sort key or filter that never reached the server, reported like the server's own errors so the tab
/// shows it in the same place.
fn view_error(message: String) -> DriverError {
    DriverError::Query {
        message,
        code: None,
    }
}

/// A table as a table tab shows it: filtered and sorted by its view.
#[derive(Debug, Clone, Copy)]
pub struct TableTarget<'a> {
    pub schema: &'a str,
    pub table: &'a str,
    pub view: &'a TableView,
}

/// Which page of a table view to read.
#[derive(Debug, Clone, Copy)]
pub struct PageRequest<'a> {
    /// The page's first row, counted from 0: where an `OFFSET` page starts, and what a page read by key reports.
    pub offset: u64,
    /// Defaults to 100 and is capped at 500.
    pub page_size: Option<u64>,
    /// The key of the row next to the page, when it is the one after or before the page shown. Ignored, and
    /// the page read by `offset`, when the view cannot be paged by key.
    pub cursor: Option<&'a KeysetCursor>,
}

/// Streams one page of a table view to `sink`.
pub async fn browse_table(
    session: &dyn Session,
    engine: EngineKind,
    target: TableTarget<'_>,
    page: PageRequest<'_>,
    sink: &dyn BatchSink,
) -> Result<BrowseResult, DriverError> {
    let TableTarget {
        schema,
        table,
        view,
    } = target;
    let page_size = clamp_page_size(page.page_size);
    let columns = session.columns(schema, table).await?;
    let parts = SelectParts::new(engine, schema, table, &columns, view)?;
    let by_key = pages_by_key(&parts.order, &columns);
    let key_columns: Vec<String> = columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.clone())
        .collect();
    let described = DescribedColumnsSink {
        inner: sink,
        table_columns: &columns,
    };
    // Without paging by key there is no key to report: an empty order captures nothing.
    let captured_order: &[OrderColumn] = if by_key { &parts.order } else { &[] };
    let capture = KeyCapture::new(&described, captured_order);
    let read = Read {
        session,
        engine,
        parts: &parts,
        page_size,
        capture: &capture,
    };
    let (summary, has_more, offset) = match page.cursor.filter(|_| by_key) {
        Some(KeysetCursor::After { key }) => read.after(key, page.offset).await?,
        Some(KeysetCursor::Before { key }) => read.before(key, page.offset).await?,
        Some(KeysetCursor::Last { rows }) => read.last(*rows, page.offset).await?,
        None => read.at_offset(page.offset).await?,
    };
    let (first_key, last_key) = if by_key { capture.keys() } else { (None, None) };
    Ok(BrowseResult {
        summary,
        has_more,
        offset,
        page_size,
        stable_order: parts.stable,
        editable: !key_columns.is_empty(),
        key_columns,
        first_key,
        last_key,
    })
}

/// Reads one page into `capture` (which passes it on to the frontend): the summary with the rows sent, whether
/// rows follow the page, and the page's offset.
struct Read<'a> {
    session: &'a dyn Session,
    engine: EngineKind,
    parts: &'a SelectParts,
    page_size: u64,
    capture: &'a KeyCapture<'a>,
}

impl Read<'_> {
    /// `LIMIT page_size + 1 OFFSET offset`: the window only keeps the page and detects the extra row.
    async fn at_offset(&self, offset: u64) -> Result<(QuerySummary, bool, u64), DriverError> {
        let select = format!(
            "{}{}{}",
            self.parts.from,
            self.parts.filter,
            order_by(self.engine, &self.parts.order)
        );
        // PostgreSQL's OFFSET is a bigint.
        let bounded = offset.min(i64::MAX.unsigned_abs());
        let sql = format!("{select} LIMIT {} OFFSET {bounded}", self.page_size + 1);
        let window = WindowSink::new(self.capture, RowWindow::new(0, self.page_size));
        let mut summary = self.session.execute(&sql, &[], &window).await?;
        summary.rows_returned = window.forwarded();
        Ok((summary, window.has_more(), offset))
    }

    /// The page after the row with `key`, which starts at `offset`.
    async fn after(
        &self,
        key: &[Cell],
        offset: u64,
    ) -> Result<(QuerySummary, bool, u64), DriverError> {
        let (sql, params) =
            self.parts
                .after_key_sql(self.engine, &self.parts.order, key, self.page_size)?;
        let window = WindowSink::new(self.capture, RowWindow::new(0, self.page_size));
        let mut summary = self.session.execute(&sql, &params, &window).await?;
        summary.rows_returned = window.forwarded();
        Ok((summary, window.has_more(), offset))
    }

    /// The page before the row with `key`, which starts at `offset`: read backwards from that row, then turned
    /// around. When fewer rows than a page come before it, the rows shifted since the page was read, and the
    /// first page is read instead.
    async fn before(
        &self,
        key: &[Cell],
        offset: u64,
    ) -> Result<(QuerySummary, bool, u64), DriverError> {
        let backwards = reversed(&self.parts.order);
        let (sql, params) =
            self.parts
                .after_key_sql(self.engine, &backwards, key, self.page_size)?;
        let collected = CollectedRows::default();
        let window = WindowSink::new(&collected, RowWindow::new(0, self.page_size));
        let mut summary = self.session.execute(&sql, &params, &window).await?;
        let (columns, mut rows) = collected.take();
        if (rows.len() as u64) < self.page_size {
            return self.at_offset(0).await;
        }
        rows.reverse();
        summary.rows_returned = window.forwarded();
        self.capture.columns(columns)?;
        self.capture.rows(rows)?;
        // The page this one was read back from follows it.
        Ok((summary, true, offset))
    }

    /// The last page, `rows` long, which starts at `offset`: read backwards from the end of the order, then
    /// turned around, so it costs what the first page costs. Fewer rows than asked for mean the view shrank
    /// since it was counted to less than one page, so they are all of it, at 0. Rows added or deleted
    /// elsewhere since the count still leave the view's real last rows on the page; only their numbering
    /// follows the count.
    async fn last(&self, rows: u64, offset: u64) -> Result<(QuerySummary, bool, u64), DriverError> {
        let wanted = rows.clamp(1, self.page_size);
        let sql = self.parts.last_rows_sql(self.engine, wanted);
        let collected = CollectedRows::default();
        let window = WindowSink::new(&collected, RowWindow::new(0, wanted));
        let mut summary = self.session.execute(&sql, &[], &window).await?;
        let (columns, mut page) = collected.take();
        let offset = if (page.len() as u64) < wanted {
            0
        } else {
            offset
        };
        page.reverse();
        summary.rows_returned = window.forwarded();
        self.capture.columns(columns)?;
        self.capture.rows(page)?;
        Ok((summary, false, offset))
    }
}

/// Result columns only carry name and type; this fills in nullability and the primary key from the table's
/// own columns (same names, since the page is `SELECT *`), so the grid gets them with the first event.
struct DescribedColumnsSink<'a> {
    inner: &'a dyn BatchSink,
    table_columns: &'a [ColumnMeta],
}

impl BatchSink for DescribedColumnsSink<'_> {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        let described = columns
            .into_iter()
            .map(|column| describe(column, self.table_columns))
            .collect();
        self.inner.columns(described)
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.inner.rows(rows)
    }
}

fn describe(column: ColumnMeta, table_columns: &[ColumnMeta]) -> ColumnMeta {
    let Some(table_column) = table_columns
        .iter()
        .find(|table_column| table_column.name == column.name)
    else {
        return column;
    };
    ColumnMeta {
        nullable: table_column.nullable,
        is_primary_key: table_column.is_primary_key,
        ..column
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::SortKey;
    use crate::drivers::contract::{RecordingSink, SinkEvent};
    use crate::drivers::fake::FakeSession;

    fn column(name: &str, key: bool) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            type_name: "int8".into(),
            nullable: None,
            is_primary_key: key,
            source: None,
        }
    }

    fn target(table: &str) -> TableTarget<'_> {
        TableTarget {
            schema: "public",
            table,
            view: &NO_VIEW,
        }
    }

    static NO_VIEW: TableView = TableView {
        sort: Vec::new(),
        filter: None,
    };

    fn sorted(keys: &[(&str, SortDirection)], filter: Option<&str>) -> TableView {
        TableView {
            sort: keys
                .iter()
                .map(|(column, direction)| SortKey {
                    column: (*column).into(),
                    direction: *direction,
                })
                .collect(),
            filter: filter.map(Into::into),
        }
    }

    #[test]
    fn sort_keys_come_first_and_the_key_breaks_ties() {
        let columns = [
            column("id", true),
            column("total", false),
            column("na`me", false),
        ];
        let view = sorted(
            &[
                ("total", SortDirection::Desc),
                ("na`me", SortDirection::Asc),
            ],
            None,
        );

        let (sql, stable) =
            select_all_sql(EngineKind::MySql, "shop", "orders", &columns, &view).unwrap();

        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` ORDER BY `total` DESC, `na``me` ASC, `id`"
        );
        assert!(stable);
    }

    #[test]
    fn a_sorted_key_column_is_not_repeated_and_repeated_keys_count_once() {
        let columns = [column("a", true), column("b", true)];
        let view = sorted(
            &[("b", SortDirection::Desc), ("b", SortDirection::Asc)],
            None,
        );

        let (sql, _) =
            select_all_sql(EngineKind::Postgres, "public", "t", &columns, &view).unwrap();

        assert_eq!(
            sql,
            "SELECT * FROM \"public\".\"t\" ORDER BY \"b\" DESC, \"a\""
        );
    }

    #[test]
    fn the_filter_sits_on_its_own_lines_inside_parentheses() {
        let columns = [column("id", true), column("total", false)];
        let view = sorted(
            &[("total", SortDirection::Asc)],
            Some("  total > 20 -- big ones  "),
        );

        let (sql, _) = browse_sql(
            EngineKind::Postgres,
            "public",
            "orders",
            &columns,
            &view,
            0,
            50,
        )
        .unwrap();

        assert_eq!(
            sql,
            "SELECT * FROM \"public\".\"orders\" WHERE (\ntotal > 20 -- big ones\n) \
             ORDER BY \"total\" ASC, \"id\" LIMIT 51 OFFSET 0"
        );
    }

    #[test]
    fn a_blank_filter_is_no_filter() {
        let view = sorted(&[], Some("  \n "));

        let (sql, _) = select_all_sql(EngineKind::Postgres, "public", "t", &[], &view).unwrap();

        assert_eq!(sql, "SELECT * FROM \"public\".\"t\"");
    }

    #[test]
    fn an_unknown_sort_column_or_a_bad_filter_never_reaches_sql() {
        let columns = [column("id", true)];
        let unknown = sorted(&[("nope", SortDirection::Asc)], None);
        let breaking = sorted(&[], Some("1 = 1; drop table t"));

        for view in [unknown, breaking] {
            let result = select_all_sql(EngineKind::Postgres, "public", "t", &columns, &view);

            assert!(
                matches!(result, Err(DriverError::Query { code: None, .. })),
                "{view:?}: {result:?}"
            );
        }
    }

    #[tokio::test]
    async fn browse_runs_the_view_query() {
        let session = FakeSession::with_rows(250, 500);
        let view = sorted(&[("id", SortDirection::Desc)], Some("id > 3"));

        browse_table(
            &session,
            EngineKind::Postgres,
            TableTarget {
                view: &view,
                ..target("items")
            },
            PageRequest {
                offset: 0,
                page_size: Some(25),
                cursor: None,
            },
            &RecordingSink::default(),
        )
        .await
        .unwrap();

        assert_eq!(
            session.executed(),
            [
                "SELECT * FROM \"public\".\"items\" WHERE (\nid > 3\n) ORDER BY \"id\" DESC LIMIT 26 OFFSET 0"
            ]
        );
    }

    #[test]
    fn postgres_orders_by_the_quoted_primary_key() {
        let columns = [column("id", true), column("name", false)];

        let (sql, stable) = browse_sql(
            EngineKind::Postgres,
            "public",
            "it\"ems",
            &columns,
            &TableView::default(),
            200,
            100,
        )
        .unwrap();

        assert_eq!(
            sql,
            "SELECT * FROM \"public\".\"it\"\"ems\" ORDER BY \"id\" LIMIT 101 OFFSET 200"
        );
        assert!(stable);
    }

    #[test]
    fn mysql_quotes_with_backticks_and_orders_by_every_key_column() {
        let columns = [column("a", true), column("b", true), column("c", false)];

        let (sql, _) = browse_sql(
            EngineKind::MySql,
            "shop",
            "orders",
            &columns,
            &TableView::default(),
            0,
            100,
        )
        .unwrap();

        assert_eq!(
            sql,
            "SELECT * FROM `shop`.`orders` ORDER BY `a`, `b` LIMIT 101 OFFSET 0"
        );
    }

    #[test]
    fn the_whole_table_is_ordered_by_the_key_and_has_no_limit() {
        let columns = [column("id", true), column("name", false)];

        let (sql, stable) = select_all_sql(
            EngineKind::MySql,
            "shop",
            "orders",
            &columns,
            &TableView::default(),
        )
        .unwrap();

        assert_eq!(sql, "SELECT * FROM `shop`.`orders` ORDER BY `id`");
        assert!(stable);
    }

    #[test]
    fn without_a_primary_key_there_is_no_order_and_the_page_is_unstable() {
        let (sql, stable) = browse_sql(
            EngineKind::Postgres,
            "public",
            "log",
            &[column("msg", false)],
            &TableView::default(),
            0,
            100,
        )
        .unwrap();

        assert_eq!(sql, "SELECT * FROM \"public\".\"log\" LIMIT 101 OFFSET 0");
        assert!(!stable);
    }

    #[test]
    fn result_columns_get_the_table_key_and_nullability() {
        let table = [
            ColumnMeta {
                nullable: Some(false),
                ..column("id", true)
            },
            ColumnMeta {
                nullable: Some(true),
                ..column("name", false)
            },
        ];
        let sink = RecordingSink::default();
        let described = DescribedColumnsSink {
            inner: &sink,
            table_columns: &table,
        };
        // What a driver reports for `SELECT *`: names and types only.
        let bare = |name: &str| ColumnMeta {
            name: name.into(),
            type_name: "int8".into(),
            nullable: None,
            is_primary_key: false,
            source: None,
        };

        described
            .columns(vec![bare("id"), bare("name"), bare("computed")])
            .unwrap();

        let events = sink.events();
        let [SinkEvent::Columns(columns)] = events.as_slice() else {
            panic!("expected one columns event");
        };
        assert_eq!(
            columns
                .iter()
                .map(|column| (column.name.as_str(), column.nullable, column.is_primary_key))
                .collect::<Vec<_>>(),
            [
                ("id", Some(false), true),
                ("name", Some(true), false),
                ("computed", None, false),
            ]
        );
    }

    #[test]
    fn a_huge_offset_fits_a_bigint() {
        let (sql, _) = browse_sql(
            EngineKind::Postgres,
            "public",
            "t",
            &[],
            &TableView::default(),
            u64::MAX,
            100,
        )
        .unwrap();

        assert!(sql.ends_with("OFFSET 9223372036854775807"));
    }

    #[tokio::test]
    async fn browse_sends_one_page_and_says_whether_more_exist() {
        let session = FakeSession::with_rows(250, 500);
        let sink = RecordingSink::default();

        let result = browse_table(
            &session,
            EngineKind::Postgres,
            target("items"),
            PageRequest {
                offset: 0,
                page_size: None,
                cursor: None,
            },
            &sink,
        )
        .await
        .unwrap();

        assert_eq!(result.summary.rows_returned, 100);
        assert!(result.has_more);
        assert!(result.stable_order);
        assert_eq!(result.key_columns, ["id"]);
        assert!(result.editable);
        assert_eq!(
            session.executed(),
            ["SELECT * FROM \"public\".\"items\" ORDER BY \"id\" LIMIT 101 OFFSET 0"]
        );
        let sent: usize = sink
            .events()
            .iter()
            .map(|event| match event {
                SinkEvent::Rows(rows) => rows.len(),
                SinkEvent::Columns(_) => 0,
            })
            .sum();
        assert_eq!(sent, 100);
    }

    #[tokio::test]
    async fn a_smaller_page_size_changes_the_limit_and_the_rows_sent() {
        let session = FakeSession::with_rows(250, 500);
        let sink = RecordingSink::default();

        let result = browse_table(
            &session,
            EngineKind::Postgres,
            target("items"),
            PageRequest {
                offset: 30,
                page_size: Some(25),
                cursor: None,
            },
            &sink,
        )
        .await
        .unwrap();

        assert_eq!(result.summary.rows_returned, 25);
        assert_eq!(result.page_size, 25);
        assert!(result.has_more);
        assert_eq!(
            session.executed(),
            ["SELECT * FROM \"public\".\"items\" ORDER BY \"id\" LIMIT 26 OFFSET 30"]
        );
    }

    #[tokio::test]
    async fn the_last_page_has_no_more() {
        // The fake ignores OFFSET, so 60 rows stand for the last page.
        let session = FakeSession::with_rows(60, 500);

        let result = browse_table(
            &session,
            EngineKind::Postgres,
            target("items"),
            PageRequest {
                offset: 200,
                page_size: None,
                cursor: None,
            },
            &RecordingSink::default(),
        )
        .await
        .unwrap();

        assert_eq!(result.summary.rows_returned, 60);
        assert!(!result.has_more);
        assert_eq!(result.offset, 200);
    }

    fn forwarded_ids(sink: &RecordingSink) -> Vec<Cell> {
        sink.events()
            .into_iter()
            .flat_map(|event| match event {
                SinkEvent::Rows(rows) => rows,
                SinkEvent::Columns(_) => Vec::new(),
            })
            .map(|row| row[0].clone())
            .collect()
    }

    async fn last_page(session: &FakeSession, offset: u64, rows: u64) -> (Vec<Cell>, BrowseResult) {
        let sink = RecordingSink::default();
        let cursor = KeysetCursor::Last { rows };
        let result = browse_table(
            session,
            EngineKind::Postgres,
            target("items"),
            PageRequest {
                offset,
                page_size: Some(25),
                cursor: Some(&cursor),
            },
            &sink,
        )
        .await
        .unwrap();
        (forwarded_ids(&sink), result)
    }

    #[tokio::test]
    async fn the_last_page_is_read_backwards_and_turned_around() {
        // The fake ignores ORDER BY, so ids 1 to 12 arrive as the reversed order would send them.
        let session = FakeSession::with_rows(12, 500);

        let (ids, result) = last_page(&session, 225, 12).await;

        assert_eq!(
            session.executed(),
            ["SELECT * FROM \"public\".\"items\" ORDER BY \"id\" DESC LIMIT 12"]
        );
        assert_eq!(ids, (1..=12).rev().map(Cell::Int).collect::<Vec<_>>());
        assert_eq!(result.offset, 225);
        assert!(!result.has_more);
        assert_eq!(result.first_key, Some(vec![Cell::Int(12)]));
        assert_eq!(result.summary.rows_returned, 12);
    }

    #[tokio::test]
    async fn a_last_page_never_holds_more_than_a_page() {
        let session = FakeSession::with_rows(60, 500);

        let (ids, _) = last_page(&session, 200, 1_000).await;

        assert_eq!(ids.len(), 25);
        assert!(session.executed()[0].ends_with("LIMIT 25"));
    }

    #[tokio::test]
    async fn a_last_page_shorter_than_asked_is_the_whole_view_at_the_start() {
        let session = FakeSession::with_rows(3, 500);

        let (ids, result) = last_page(&session, 225, 12).await;

        assert_eq!(ids.len(), 3);
        assert_eq!(result.offset, 0);
        assert!(!result.has_more);
    }

    #[tokio::test]
    async fn without_a_key_order_the_last_page_is_read_by_offset() {
        let session = FakeSession::with_rows(5, 500);
        let view = sorted(&[("name", SortDirection::Asc)], None);
        let cursor = KeysetCursor::Last { rows: 5 };

        browse_table(
            &session,
            EngineKind::Postgres,
            TableTarget {
                view: &view,
                ..target("items")
            },
            PageRequest {
                offset: 100,
                page_size: Some(25),
                cursor: Some(&cursor),
            },
            &RecordingSink::default(),
        )
        .await
        .unwrap();

        assert!(session.executed()[0].ends_with("LIMIT 26 OFFSET 100"));
    }

    #[tokio::test]
    async fn an_unknown_table_is_an_error_before_any_page_query() {
        let session = FakeSession::with_rows(5, 2);

        let result = browse_table(
            &session,
            EngineKind::Postgres,
            target("nope"),
            PageRequest {
                offset: 0,
                page_size: None,
                cursor: None,
            },
            &RecordingSink::default(),
        )
        .await;

        assert!(matches!(result, Err(DriverError::Query { .. })));
        assert!(session.executed().is_empty());
    }
}
