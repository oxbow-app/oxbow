//! The row a foreign key points at, read whole for the grid's peek: the referenced table's page filtered by the
//! key, as Open Referenced Row would show it, without opening a tab.

use std::sync::Mutex;

use serde::Serialize;

use crate::domain::{ColumnMeta, DriverError, Row, TableView};
use crate::drivers::{BatchSink, SinkFlow};
use crate::edits::{KeyValue, key_filter};

use super::browse::{PageRequest, TableTarget};
use super::error::SessionError;
use super::table_reader::TableReader;

/// Two rows are enough to tell a key that matches one row from one that matches several.
const PEEK_ROWS: u64 = 2;

/// The row a key matches, with its table's columns.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRow {
    pub columns: Vec<ColumnMeta>,
    /// `None` when no row has this key (a dangling reference).
    pub values: Option<Row>,
    /// More than one row has this key: the key is not unique in its table, and `values` is the first.
    pub ambiguous: bool,
}

impl TableReader {
    /// The row of `schema.table` whose `key` columns hold these values, read like a page of its table tab
    /// (on the session, so it sees the open transaction's changes).
    pub async fn key_row(
        &self,
        session_id: &str,
        schema: &str,
        table: &str,
        key: &[KeyValue],
    ) -> Result<KeyRow, SessionError> {
        let engine = self.pool().engine(session_id)?;
        let view = TableView {
            sort: Vec::new(),
            filter: key_filter(engine, &[key]),
        };
        let target = TableTarget {
            schema,
            table,
            view: &view,
        };
        let page = PageRequest {
            offset: 0,
            page_size: Some(PEEK_ROWS),
            cursor: None,
        };
        let sink = KeepPage::default();
        self.browse_table(session_id, target, page, &sink).await?;
        Ok(sink.into_key_row())
    }
}

/// Keeps a page's columns and rows.
#[derive(Default)]
struct KeepPage {
    columns: Mutex<Vec<ColumnMeta>>,
    rows: Mutex<Vec<Row>>,
}

impl KeepPage {
    fn into_key_row(self) -> KeyRow {
        let columns = self
            .columns
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut rows = self
            .rows
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ambiguous = rows.len() > 1;
        rows.truncate(1);
        KeyRow {
            columns,
            values: rows.pop(),
            ambiguous,
        }
    }
}

impl BatchSink for KeepPage {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        *self
            .columns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = columns;
        Ok(())
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(rows);
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Cell;

    fn column(name: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.to_owned(),
            type_name: "int4".to_owned(),
            nullable: None,
            is_primary_key: true,
            source: None,
        }
    }

    #[test]
    fn keeps_the_only_row() {
        let sink = KeepPage::default();
        sink.columns(vec![column("id")]).unwrap();
        sink.rows(vec![vec![Cell::Int(7)]]).unwrap();

        let row = sink.into_key_row();

        assert_eq!(row.values, Some(vec![Cell::Int(7)]));
        assert!(!row.ambiguous);
        assert_eq!(row.columns, vec![column("id")]);
    }

    #[test]
    fn no_row_for_a_dangling_key() {
        let sink = KeepPage::default();
        sink.columns(vec![column("id")]).unwrap();

        let row = sink.into_key_row();

        assert_eq!(row.values, None);
        assert!(!row.ambiguous);
    }

    #[test]
    fn several_rows_keep_the_first_and_say_so() {
        let sink = KeepPage::default();
        sink.columns(vec![column("id")]).unwrap();
        sink.rows(vec![vec![Cell::Int(1)], vec![Cell::Int(2)]])
            .unwrap();

        let row = sink.into_key_row();

        assert_eq!(row.values, Some(vec![Cell::Int(1)]));
        assert!(row.ambiguous);
    }
}
