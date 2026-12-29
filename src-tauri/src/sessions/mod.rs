//! Live database sessions: opening them, running statements, buffering results and browsing tables.

mod browse;
mod catalog_reader;
pub mod commands;
mod connector;
mod cursor;
mod edit_target;
mod error;
mod key_row;
mod keyset;
mod live_session;
mod memory_budget;
mod pool;
mod query_run;
mod result_order;
mod result_store;
mod row_bytes;
mod row_count;
mod row_window;
mod runner;
mod running_counts;
mod services;
mod table_reader;
#[cfg(test)]
mod tests;
mod transaction;
mod transaction_control;

pub use browse::{
    BrowseResult, PageRequest, TableTarget, browse_sql, browse_table, select_all_sql,
};
pub use catalog_reader::CatalogReader;
pub use connector::{Login, SessionConnector};
pub use cursor::{CURSOR_IDLE_LIMIT, CursorCommand, CursorRemote, CursorState, Progress};
pub use edit_target::{EditTarget, edit_target};
pub use error::{ConnectionReset, SessionError};
pub use key_row::KeyRow;
pub use keyset::KeysetCursor;
pub use live_session::{ConnectionEvent, ConnectionListener, ConnectionStatus};
pub use memory_budget::{BufferCharge, MemoryBudget};
pub use pool::{ExclusiveSession, IDLE_CHECK_AFTER, OpenSessionInfo, SessionPool, SideConnection};
pub use query_run::{BufferingSink, RESULT_ROW_CAP, RunLimits, execute_buffered};
pub use result_order::{ColumnOrder, compare_cells, sorted_order};
pub use result_store::{FetchedPage, ResultSnapshot, ResultStore, SortSource};
pub use row_count::{TableRowCount, count_rows, count_sql};
pub use row_window::{DEFAULT_PAGE_ROWS, MAX_PAGE_ROWS, RowWindow, WindowSink, clamp_page_size};
pub use runner::{FetchMoreResult, RunResult, StatementRunner};
pub use services::{SessionServices, SessionServicesBuilder};
pub use table_reader::TableReader;
pub use transaction::{
    TransactionEvent, TransactionListener, TransactionRefusal, TransactionState,
};
pub use transaction_control::TransactionControl;
