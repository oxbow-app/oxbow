//! How many rows a table tab's view holds: an exact `COUNT(*)` with the tab's filter.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;

use crate::domain::{Cell, ColumnMeta, DriverError, EngineKind, Row, TableView};
use crate::drivers::{BatchSink, Session, SinkFlow};

use super::browse::{TableTarget, filter_clause, qualified_name};

/// What `count_table_rows` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRowCount {
    /// Rows matching the view's filter (every row without one).
    pub rows: u64,
}

/// `SELECT COUNT(*)` over the rows a table view's pages show: the same `WHERE` as `select_all_sql`, no
/// order (it does not change the count).
pub fn count_sql(
    engine: EngineKind,
    schema: &str,
    table: &str,
    view: &TableView,
) -> Result<String, DriverError> {
    let filter = filter_clause(engine, view)?;
    Ok(format!(
        "SELECT COUNT(*) FROM {}{filter}",
        qualified_name(engine, schema, table)
    ))
}

/// Counts the rows of a table view on `session`, stopped by the server after `timeout` when given.
pub async fn count_rows(
    session: &dyn Session,
    engine: EngineKind,
    target: TableTarget<'_>,
    timeout: Option<Duration>,
) -> Result<u64, DriverError> {
    let sql = count_sql(engine, target.schema, target.table, target.view)?;
    let sink = FirstCellSink::default();
    session
        .execute_with_timeout(&sql, &[], &sink, timeout)
        .await?;
    sink.count()
}

/// Keeps the first cell of the first row: the count.
#[derive(Default)]
struct FirstCellSink {
    cell: Mutex<Option<Cell>>,
}

impl FirstCellSink {
    fn count(self) -> Result<u64, DriverError> {
        let cell = self
            .cell
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cell.as_ref()
            .and_then(count_from_cell)
            .ok_or_else(|| DriverError::Query {
                message: format!("COUNT(*) returned {cell:?} instead of a row count"),
                code: None,
            })
    }
}

impl BatchSink for FirstCellSink {
    fn columns(&self, _columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let mut slot = self
            .cell
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_none() {
            *slot = rows
                .into_iter()
                .next()
                .and_then(|row| row.into_iter().next());
        }
        Ok(SinkFlow::Continue)
    }
}

/// Every engine answers `COUNT(*)` with an integer; text is accepted too, for a driver that reports a big
/// integer type as text.
fn count_from_cell(cell: &Cell) -> Option<u64> {
    match cell {
        Cell::Int(rows) => u64::try_from(*rows).ok(),
        Cell::Decimal(text) | Cell::Text(text) => text.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::SortDirection;
    use crate::domain::SortKey;
    use crate::drivers::fake::FakeSession;

    fn filtered(filter: Option<&str>) -> TableView {
        TableView {
            sort: vec![SortKey {
                column: "total".into(),
                direction: SortDirection::Desc,
            }],
            filter: filter.map(Into::into),
        }
    }

    #[test]
    fn postgres_counts_the_quoted_table_without_its_sort() {
        let sql = count_sql(EngineKind::Postgres, "public", "it\"ems", &filtered(None)).unwrap();

        assert_eq!(sql, "SELECT COUNT(*) FROM \"public\".\"it\"\"ems\"");
    }

    #[test]
    fn mysql_counts_with_backticks_and_the_filter_on_its_own_lines() {
        let sql = count_sql(
            EngineKind::MySql,
            "shop",
            "or`ders",
            &filtered(Some(" total > 20 -- big ones ")),
        )
        .unwrap();

        assert_eq!(
            sql,
            "SELECT COUNT(*) FROM `shop`.`or``ders` WHERE (\ntotal > 20 -- big ones\n)"
        );
    }

    #[test]
    fn sqlite_counts_in_the_main_schema() {
        let sql = count_sql(
            EngineKind::Sqlite,
            "main",
            "items",
            &filtered(Some("id > 3")),
        )
        .unwrap();

        assert_eq!(
            sql,
            "SELECT COUNT(*) FROM \"main\".\"items\" WHERE (\nid > 3\n)"
        );
    }

    #[test]
    fn a_blank_filter_counts_every_row() {
        let sql = count_sql(
            EngineKind::Postgres,
            "public",
            "t",
            &filtered(Some("  \n ")),
        )
        .unwrap();

        assert_eq!(sql, "SELECT COUNT(*) FROM \"public\".\"t\"");
    }

    #[test]
    fn a_filter_that_would_end_the_statement_never_reaches_sql() {
        let result = count_sql(
            EngineKind::Postgres,
            "public",
            "t",
            &filtered(Some("1 = 1; drop table t")),
        );

        assert!(matches!(result, Err(DriverError::Query { code: None, .. })));
    }

    #[test]
    fn a_count_reads_integers_and_integer_text() {
        assert_eq!(count_from_cell(&Cell::Int(42)), Some(42));
        assert_eq!(count_from_cell(&Cell::Decimal("7".into())), Some(7));
        assert_eq!(count_from_cell(&Cell::Int(-1)), None);
        assert_eq!(count_from_cell(&Cell::Null), None);
    }

    #[tokio::test]
    async fn count_rows_runs_the_count_with_the_timeout() {
        let session = FakeSession::with_rows(250, 100);
        let view = filtered(Some("id > 3"));
        let target = TableTarget {
            schema: "public",
            table: "items",
            view: &view,
        };

        let rows = count_rows(
            &session,
            EngineKind::Postgres,
            target,
            Some(Duration::from_secs(30)),
        )
        .await
        .unwrap();

        assert_eq!(rows, 250);
        assert_eq!(
            session.executed(),
            ["SELECT COUNT(*) FROM \"public\".\"items\" WHERE (\nid > 3\n)"]
        );
        assert_eq!(session.timeouts(), [Some(Duration::from_secs(30))]);
    }
}
