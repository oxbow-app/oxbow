//! The window of a result a page shows, applied while the driver streams: rows before the window are
//! skipped, the window is forwarded, and the first row after it stops the statement.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Deserialize;

use crate::domain::{ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, SinkFlow};

/// The most rows a page holds. No result is ever loaded beyond this into the frontend.
pub const MAX_PAGE_ROWS: u64 = 500;

/// The page size when a request names none.
pub const DEFAULT_PAGE_ROWS: u64 = 100;

/// Which rows of a result to forward: `limit` rows after skipping `offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RowWindow {
    pub offset: u64,
    /// 0 means [`DEFAULT_PAGE_ROWS`]; values above [`MAX_PAGE_ROWS`] are clamped to it.
    pub limit: u64,
}

impl Default for RowWindow {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: DEFAULT_PAGE_ROWS,
        }
    }
}

impl RowWindow {
    pub fn new(offset: u64, limit: u64) -> Self {
        Self { offset, limit }.normalized()
    }

    /// The same window with `limit` in `1..=MAX_PAGE_ROWS`.
    pub fn normalized(self) -> Self {
        let limit = match self.limit {
            0 => DEFAULT_PAGE_ROWS,
            limit => limit.min(MAX_PAGE_ROWS),
        };
        Self { limit, ..self }
    }
}

/// The page size a request asks for: none means [`DEFAULT_PAGE_ROWS`], anything else is clamped to
/// `1..=MAX_PAGE_ROWS`.
pub fn clamp_page_size(requested: Option<u64>) -> u64 {
    requested.map_or(DEFAULT_PAGE_ROWS, |size| size.clamp(1, MAX_PAGE_ROWS))
}

#[derive(Debug, Default)]
struct WindowState {
    /// Rows received from the driver that are inside or before the window.
    seen: u64,
    forwarded: u64,
    has_more: bool,
}

/// Wraps the sink that reaches the frontend and lets only the window through. Answers `Stop` as soon as it
/// has seen one row beyond the window (that row is not forwarded), which tells the driver to end the
/// statement and is how `has_more` is known without counting the whole result.
pub struct WindowSink<'a> {
    inner: &'a dyn BatchSink,
    window: RowWindow,
    state: Mutex<WindowState>,
}

impl<'a> WindowSink<'a> {
    pub fn new(inner: &'a dyn BatchSink, window: RowWindow) -> Self {
        Self {
            inner,
            window: window.normalized(),
            state: Mutex::new(WindowState::default()),
        }
    }

    /// Rows forwarded to the inner sink so far.
    pub fn forwarded(&self) -> u64 {
        self.lock().forwarded
    }

    /// Whether a row beyond the window exists.
    pub fn has_more(&self) -> bool {
        self.lock().has_more
    }

    /// The state is plain counters, so a poisoned lock still holds valid values.
    fn lock(&self) -> MutexGuard<'_, WindowState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl BatchSink for WindowSink<'_> {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.inner.columns(columns)
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let start = self.window.offset;
        let end = start.saturating_add(self.window.limit);
        let mut forward = Vec::new();
        let mut flow = SinkFlow::Continue;
        {
            let mut state = self.lock();
            for row in rows {
                if state.seen >= end {
                    state.has_more = true;
                    flow = SinkFlow::Stop;
                    break;
                }
                if state.seen >= start {
                    forward.push(row);
                }
                state.seen += 1;
            }
            state.forwarded += u64::try_from(forward.len()).unwrap_or(u64::MAX);
        }
        if forward.is_empty() {
            return Ok(flow);
        }
        // A window forwards one page and never waits, so a sink that would pause has had its rows.
        match self.inner.rows(forward)? {
            SinkFlow::Stop | SinkFlow::Pause => Ok(SinkFlow::Stop),
            SinkFlow::Continue => Ok(flow),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Cell;
    use crate::drivers::contract::{RecordingSink, SinkEvent};

    /// The driver's batch size.
    const BATCH: u64 = 500;

    fn row(id: u64) -> Row {
        vec![Cell::Int(i64::try_from(id).unwrap())]
    }

    /// Feeds ids `0..total` in batches of `BATCH`, stopping when the sink says so, like a driver.
    fn feed(sink: &dyn BatchSink, total: u64) -> u64 {
        let mut delivered = 0;
        while delivered < total {
            let end = (delivered + BATCH).min(total);
            let batch = (delivered..end).map(row).collect();
            delivered = end;
            if sink.rows(batch).unwrap() == SinkFlow::Stop {
                break;
            }
        }
        delivered
    }

    fn forwarded_ids(sink: &RecordingSink) -> Vec<i64> {
        sink.events()
            .into_iter()
            .flat_map(|event| match event {
                SinkEvent::Rows(rows) => rows,
                SinkEvent::Columns(_) => Vec::new(),
            })
            .map(|row| match row[0] {
                Cell::Int(id) => id,
                _ => panic!("rows hold ints"),
            })
            .collect()
    }

    fn page(total: u64, offset: u64, limit: u64) -> (Vec<i64>, bool, u64) {
        let recorder = RecordingSink::default();
        let window = WindowSink::new(&recorder, RowWindow::new(offset, limit));
        let delivered = feed(&window, total);
        (forwarded_ids(&recorder), window.has_more(), delivered)
    }

    #[test]
    fn exactly_one_page_of_rows_has_no_more() {
        let (ids, has_more, _) = page(100, 0, 100);

        assert_eq!(ids, (0..100).collect::<Vec<_>>());
        assert!(!has_more);
    }

    #[test]
    fn one_row_beyond_the_page_is_has_more_and_not_forwarded() {
        let (ids, has_more, _) = page(101, 0, 100);

        assert_eq!(ids.len(), 100);
        assert_eq!(ids.last(), Some(&99));
        assert!(has_more);
    }

    #[test]
    fn a_big_result_stops_the_driver_after_the_first_batch() {
        let (ids, has_more, delivered) = page(5_000, 0, 100);

        assert_eq!(ids.len(), 100);
        assert!(has_more);
        assert_eq!(
            delivered, BATCH,
            "the driver is told to stop after one batch"
        );
    }

    #[test]
    fn an_offset_inside_a_batch_skips_those_rows() {
        let (ids, has_more, _) = page(5_000, 450, 100);

        assert_eq!(ids, (450..550).collect::<Vec<_>>());
        assert!(has_more);
    }

    #[test]
    fn a_window_spanning_two_batches_is_forwarded_in_order() {
        let (ids, _, delivered) = page(5_000, 480, 100);

        assert_eq!(ids, (480..580).collect::<Vec<_>>());
        assert_eq!(delivered, BATCH * 2);
    }

    #[test]
    fn an_offset_in_a_later_batch_skips_whole_batches() {
        let (ids, has_more, _) = page(1_234, 1_200, 100);

        assert_eq!(ids, (1_200..1_234).collect::<Vec<_>>());
        assert!(!has_more);
    }

    #[test]
    fn a_window_ending_exactly_at_a_batch_boundary_peeks_into_the_next_batch() {
        let (ids, has_more, delivered) = page(2_000, 400, 100);

        assert_eq!(ids, (400..500).collect::<Vec<_>>());
        assert!(has_more, "row 500 exists, in the next batch");
        assert_eq!(delivered, BATCH * 2);
    }

    #[test]
    fn an_offset_past_the_end_forwards_nothing() {
        let (ids, has_more, _) = page(10, 50, 100);

        assert!(ids.is_empty());
        assert!(!has_more);
    }

    #[test]
    fn the_limit_is_clamped_to_the_maximum_and_zero_means_the_default() {
        assert_eq!(RowWindow::new(0, 0).limit, DEFAULT_PAGE_ROWS);
        assert_eq!(RowWindow::new(0, 10_000).limit, MAX_PAGE_ROWS);
        assert_eq!(RowWindow::new(0, 25).limit, 25);
    }

    #[test]
    fn page_sizes_are_clamped_to_one_through_five_hundred() {
        assert_eq!(clamp_page_size(None), 100);
        assert_eq!(clamp_page_size(Some(0)), 1);
        assert_eq!(clamp_page_size(Some(25)), 25);
        assert_eq!(clamp_page_size(Some(5_000)), 500);
    }

    #[test]
    fn columns_are_always_forwarded() {
        let recorder = RecordingSink::default();
        let window = WindowSink::new(&recorder, RowWindow::new(1_000, 100));

        window.columns(Vec::new()).unwrap();

        assert_eq!(recorder.events(), [SinkEvent::Columns(Vec::new())]);
    }

    #[test]
    fn a_stop_from_the_inner_sink_is_passed_on() {
        struct Stopper;
        impl BatchSink for Stopper {
            fn columns(&self, _: Vec<ColumnMeta>) -> Result<(), DriverError> {
                Ok(())
            }
            fn rows(&self, _: Vec<Row>) -> Result<SinkFlow, DriverError> {
                Ok(SinkFlow::Stop)
            }
        }
        let window = WindowSink::new(&Stopper, RowWindow::default());

        assert_eq!(window.rows(vec![row(0)]).unwrap(), SinkFlow::Stop);
    }
}
