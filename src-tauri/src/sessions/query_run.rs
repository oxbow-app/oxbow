//! Running an editor query once and buffering its rows in memory, so pages are served from the buffer and
//! never by running the query again. At the cap the statement pauses instead of stopping: the rest can be
//! fetched later from the same run (see `cursor`). It pauses the same way when the results' shared memory
//! budget is spent (see `memory_budget`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;

use crate::domain::{Cell, ColumnMeta, DriverError, QuerySummary, Row};
use crate::drivers::{BatchSink, Session, SinkFlow};

use super::cursor::{
    CursorCommand, CursorEnd, CursorRemote, CursorState, Progress, cursor_channel,
};
use super::memory_budget::BufferCharge;
use super::row_bytes::estimated_row_bytes;
use super::row_window::clamp_page_size;

/// The most rows one run buffers before it pauses. Each fetch reads this many more.
pub const RESULT_ROW_CAP: usize = 10_000;

/// Progress events go out at most this often...
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// ...or after this many new rows, whichever comes first.
const PROGRESS_ROWS: usize = 1_000;

struct BufferState {
    columns: Vec<ColumnMeta>,
    /// Rows accepted and not yet taken by [`BufferingSink::take_rows`].
    rows: Vec<Row>,
    /// Rows accepted in all, taken or not.
    accepted: usize,
    /// How many rows may be accepted before the statement pauses.
    limit: usize,
    /// Rows that arrived past `limit` or the memory budget; the next fetch takes them first.
    overflow: Vec<Row>,
    /// A row did not fit in the memory budget, so the statement paused there rather than at `limit`.
    at_memory_limit: bool,
    progress: Progress,
    last_progress: Instant,
    last_progress_rows: usize,
    pauses: u64,
}

/// Forwards the columns and the first page of rows to the frontend as they arrive, keeps every row up to the
/// limit, and reports how many rows are buffered while the rest arrives. At the first row past the limit, or
/// the first that does not fit in the memory budget, it pauses the statement and waits for a
/// [`CursorCommand`]: a fetch raises the limit and tries the budget again, a close (or the idle limit) stops
/// the statement. The first page is always kept, charged even past the budget, so a run started while the
/// budget is spent still shows its first rows.
pub struct BufferingSink {
    inner: Arc<dyn BatchSink>,
    /// What the kept rows take from the shared memory budget; the stored result holds it too.
    charge: Arc<BufferCharge>,
    /// Rows of the first page, which go to the frontend as they arrive.
    first_page_size: usize,
    idle_limit: Duration,
    state: Mutex<BufferState>,
    cursor: CursorEnd,
}

impl BufferingSink {
    /// A sink that pauses after `cap` rows or when `charge` finds no more room, and the remote that steers it
    /// from then on.
    pub fn new(
        inner: Arc<dyn BatchSink>,
        charge: Arc<BufferCharge>,
        progress: Progress,
        cap: usize,
        first_page_size: Option<u64>,
        idle_limit: Duration,
    ) -> (Arc<Self>, CursorRemote) {
        let (remote, cursor) = cursor_channel();
        let sink = Self {
            inner,
            charge,
            first_page_size: usize::try_from(clamp_page_size(first_page_size))
                .unwrap_or(usize::MAX),
            idle_limit,
            state: Mutex::new(BufferState {
                columns: Vec::new(),
                rows: Vec::new(),
                accepted: 0,
                limit: cap,
                overflow: Vec::new(),
                at_memory_limit: false,
                progress,
                last_progress: Instant::now(),
                last_progress_rows: 0,
                pauses: 0,
            }),
            cursor,
        };
        (Arc::new(sink), remote)
    }

    pub fn columns(&self) -> Vec<ColumnMeta> {
        self.lock().columns.clone()
    }

    /// The rows accepted since the last call.
    pub fn take_rows(&self) -> Vec<Row> {
        std::mem::take(&mut self.lock().rows)
    }

    /// What the kept rows take from the memory budget, for the stored result to hold.
    pub fn charge(&self) -> Arc<BufferCharge> {
        Arc::clone(&self.charge)
    }

    /// The statement paused (or last paused) because the memory budget was spent, not at the row limit.
    pub fn at_memory_limit(&self) -> bool {
        self.lock().at_memory_limit
    }

    /// How many times the statement paused so far.
    pub fn pauses(&self) -> u64 {
        self.lock().pauses
    }

    /// The statement ended: whoever waits on the cursor stops waiting.
    pub fn finish(&self) {
        self.cursor.state.send_replace(CursorState::Finished);
    }

    /// Raises the limit by `rows` (or lifts it) and accepts the overflow that now fits, in rows and in the
    /// memory budget. Pauses again when some overflow is still left.
    fn extend(&self, rows: Option<u64>, progress: Progress) -> SinkFlow {
        let mut state = self.lock();
        state.progress = progress;
        state.limit = match rows {
            Some(rows) => state
                .accepted
                .saturating_add(usize::try_from(rows).unwrap_or(usize::MAX)),
            None => usize::MAX,
        };
        let room = state.limit - state.accepted;
        let mut fits = 0;
        for row in state.overflow.iter().take(room) {
            if !self.charge.try_add(estimated_row_bytes(row)) {
                break;
            }
            fits += 1;
        }
        state.at_memory_limit = fits < state.overflow.len().min(room);
        let moved: Vec<Row> = state.overflow.drain(..fits).collect();
        state.accepted += moved.len();
        state.rows.extend(moved);
        if state.overflow.is_empty() {
            SinkFlow::Continue
        } else {
            SinkFlow::Pause
        }
    }

    /// The state is plain data, so a poisoned lock still holds valid values.
    fn lock(&self) -> MutexGuard<'_, BufferState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl BatchSink for BufferingSink {
    /// The columns are kept with the rows, so the stored result can be exported later.
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.lock().columns.clone_from(&columns);
        self.inner.columns(columns)
    }

    /// The sources (and keys) tell whether the result can be edited in the grid.
    fn wants_sources(&self) -> bool {
        true
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        let page_size = self.first_page_size;
        let mut first_page = Vec::new();
        let (flow, report) = {
            let mut state = self.lock();
            for row in rows {
                if state.accepted >= state.limit || state.at_memory_limit {
                    state.overflow.push(row);
                    continue;
                }
                let bytes = estimated_row_bytes(&row);
                if state.accepted < page_size {
                    self.charge.force_add(bytes);
                    first_page.push(row.clone());
                } else if !self.charge.try_add(bytes) {
                    state.at_memory_limit = true;
                    state.overflow.push(row);
                    continue;
                }
                state.accepted += 1;
                state.rows.push(row);
            }
            let flow = if state.overflow.is_empty() {
                SinkFlow::Continue
            } else {
                SinkFlow::Pause
            };
            let due = state.accepted - state.last_progress_rows >= PROGRESS_ROWS
                || state.last_progress.elapsed() >= PROGRESS_INTERVAL;
            // Progress is for the part that arrives after the first page is on screen.
            let report =
                (due && state.accepted > page_size && flow == SinkFlow::Continue).then(|| {
                    state.last_progress = Instant::now();
                    state.last_progress_rows = state.accepted;
                    (Arc::clone(&state.progress), state.accepted)
                });
            (flow, report)
        };
        if !first_page.is_empty() && self.inner.rows(first_page)? == SinkFlow::Stop {
            return Ok(SinkFlow::Stop);
        }
        if let Some((progress, buffered)) = report {
            progress(u64::try_from(buffered).unwrap_or(u64::MAX));
        }
        Ok(flow)
    }

    /// Says it paused, then waits for the next command: a fetch reads on, a close, a dropped remote or the
    /// idle limit stop the statement.
    fn resume(&self) -> BoxFuture<'_, SinkFlow> {
        Box::pin(async move {
            let pauses = {
                let mut state = self.lock();
                state.pauses += 1;
                state.pauses
            };
            self.cursor.state.send_replace(CursorState::Paused(pauses));
            let command = {
                let mut commands = self.cursor.commands.lock().await;
                tokio::time::timeout(self.idle_limit, commands.recv()).await
            };
            let Ok(Some(CursorCommand::Fetch { rows, progress })) = command else {
                return SinkFlow::Stop;
            };
            self.cursor.state.send_replace(CursorState::Running);
            self.extend(rows, progress)
        })
    }
}

/// What bounds one buffered run.
#[derive(Debug, Clone, Copy)]
pub struct RunLimits {
    /// The rows buffered before the statement pauses.
    pub cap: usize,
    /// Rows of the first page sent to the sink; `None` for the default.
    pub page_size: Option<u64>,
    /// How long the statement may run (the connection's query timeout); `None` for no limit.
    pub timeout: Option<Duration>,
}

/// Runs `sql` through `sink` to its end or until the sink stops it, then tells the cursor it finished.
/// Meant to be spawned: `held` (the session's statement lock) is given back with the outcome, so it is held
/// for as long as the statement may still read rows, paused included.
pub async fn execute_buffered<H>(
    session: Arc<dyn Session>,
    sql: String,
    params: Vec<Cell>,
    timeout: Option<Duration>,
    sink: Arc<BufferingSink>,
    held: H,
) -> (Result<QuerySummary, DriverError>, H) {
    let outcome = session
        .execute_with_timeout(&sql, &params, &*sink, timeout)
        .await;
    sink.finish();
    (outcome, held)
}
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::domain::Cell;
    use crate::drivers::contract::{RecordingSink, SinkEvent};
    use crate::drivers::fake::FakeSession;
    use crate::sessions::memory_budget::MemoryBudget;

    fn row(id: i64) -> Row {
        vec![Cell::Int(id)]
    }

    fn no_progress() -> Progress {
        Arc::new(|_| {})
    }

    fn unlimited() -> Arc<BufferCharge> {
        BufferCharge::new(Arc::new(MemoryBudget::new(u64::MAX)))
    }

    /// The bytes `count` rows of [`row`] are charged.
    fn bytes_of(count: u64) -> u64 {
        estimated_row_bytes(&row(0)) * count
    }

    fn buffering(
        recorder: &Arc<RecordingSink>,
        cap: usize,
        page_size: Option<u64>,
    ) -> (Arc<BufferingSink>, CursorRemote) {
        BufferingSink::new(
            Arc::clone(recorder) as Arc<dyn BatchSink>,
            unlimited(),
            no_progress(),
            cap,
            page_size,
            Duration::from_secs(60),
        )
    }

    fn forwarded(sink: &RecordingSink) -> usize {
        sink.events()
            .iter()
            .map(|event| match event {
                SinkEvent::Rows(rows) => rows.len(),
                SinkEvent::Columns(_) => 0,
            })
            .sum()
    }

    fn fetch(rows: Option<u64>) -> CursorCommand {
        CursorCommand::Fetch {
            rows,
            progress: no_progress(),
        }
    }

    #[test]
    fn only_the_first_page_is_forwarded_but_every_row_is_buffered() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 10_000, None);

        sink.rows((0..500).map(row).collect()).unwrap();
        sink.rows((500..800).map(row).collect()).unwrap();

        assert_eq!(forwarded(&recorder), 100);
        assert_eq!(sink.take_rows().len(), 800);
    }

    #[test]
    fn a_requested_page_size_sets_the_first_page() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 10_000, Some(25));

        sink.rows((0..500).map(row).collect()).unwrap();

        assert_eq!(forwarded(&recorder), 25);
    }

    #[test]
    fn the_first_page_spans_small_batches() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 10_000, None);

        for start in (0..150).step_by(30) {
            sink.rows((start..start + 30).map(row).collect()).unwrap();
        }

        assert_eq!(forwarded(&recorder), 100);
    }

    #[test]
    fn a_row_beyond_the_cap_pauses_and_is_kept_for_later() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 600, None);

        assert_eq!(
            sink.rows((0..500).map(row).collect()).unwrap(),
            SinkFlow::Continue
        );
        assert_eq!(
            sink.rows((500..1000).map(row).collect()).unwrap(),
            SinkFlow::Pause
        );

        assert_eq!(sink.take_rows().len(), 600);
        assert_eq!(
            sink.extend(Some(100), no_progress()),
            SinkFlow::Pause,
            "300 kept rows are still past the new limit"
        );
        let next = sink.take_rows();
        assert_eq!(next.first(), Some(&row(600)));
        assert_eq!(next.len(), 100);
        assert_eq!(sink.extend(None, no_progress()), SinkFlow::Continue);
        assert_eq!(sink.take_rows().len(), 300);
    }

    /// A sink with a first page of one row, charging `budget`.
    fn budgeted(budget: &Arc<MemoryBudget>) -> (Arc<BufferingSink>, CursorRemote) {
        BufferingSink::new(
            Arc::new(RecordingSink::default()),
            BufferCharge::new(Arc::clone(budget)),
            no_progress(),
            usize::MAX,
            Some(1),
            Duration::from_secs(60),
        )
    }

    #[test]
    fn a_run_pauses_at_the_memory_budget_and_keeps_what_fits() {
        let budget = Arc::new(MemoryBudget::new(bytes_of(10)));
        let (sink, _remote) = budgeted(&budget);

        let flow = sink.rows((0..50).map(row).collect()).unwrap();

        assert_eq!(flow, SinkFlow::Pause);
        assert!(sink.at_memory_limit());
        assert_eq!(sink.take_rows().len(), 10);
        assert_eq!(budget.used(), bytes_of(10));
    }

    #[test]
    fn a_fetch_while_the_budget_is_spent_reads_nothing_and_pauses_again() {
        let budget = Arc::new(MemoryBudget::new(bytes_of(10)));
        let (sink, _remote) = budgeted(&budget);
        sink.rows((0..50).map(row).collect()).unwrap();
        sink.take_rows();

        assert_eq!(sink.extend(None, no_progress()), SinkFlow::Pause);

        assert!(sink.at_memory_limit());
        assert!(sink.take_rows().is_empty());
    }

    #[test]
    fn freeing_another_result_lets_a_fetch_read_on() {
        let budget = Arc::new(MemoryBudget::new(bytes_of(20)));
        let (other, _other_remote) = budgeted(&budget);
        other.rows((0..10).map(row).collect()).unwrap();
        let (sink, _remote) = budgeted(&budget);
        sink.rows((0..50).map(row).collect()).unwrap();
        assert_eq!(
            sink.take_rows().len(),
            10,
            "the two results share the budget"
        );

        drop(other);

        assert_eq!(sink.extend(None, no_progress()), SinkFlow::Pause);
        assert_eq!(sink.take_rows().len(), 10);
    }

    #[test]
    fn the_first_page_is_kept_even_when_the_budget_is_spent() {
        let budget = Arc::new(MemoryBudget::new(0));
        let (sink, _remote) = BufferingSink::new(
            Arc::new(RecordingSink::default()),
            BufferCharge::new(Arc::clone(&budget)),
            no_progress(),
            usize::MAX,
            Some(3),
            Duration::from_secs(60),
        );

        assert_eq!(
            sink.rows((0..5).map(row).collect()).unwrap(),
            SinkFlow::Pause
        );

        assert_eq!(sink.take_rows().len(), 3);
        assert!(sink.at_memory_limit());
    }

    #[test]
    fn the_row_cap_is_not_the_memory_limit() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 10, None);

        sink.rows((0..20).map(row).collect()).unwrap();

        assert!(!sink.at_memory_limit());
    }

    #[test]
    fn exactly_the_cap_does_not_pause() {
        let recorder = Arc::new(RecordingSink::default());
        let (sink, _remote) = buffering(&recorder, 500, None);

        let flow = sink.rows((0..500).map(row).collect()).unwrap();

        assert_eq!(flow, SinkFlow::Continue);
    }

    #[test]
    fn progress_is_reported_after_the_first_page_every_thousand_rows() {
        let recorder = Arc::new(RecordingSink::default());
        let reported = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let progress: Progress = {
            let (reported, calls) = (Arc::clone(&reported), Arc::clone(&calls));
            Arc::new(move |buffered| {
                reported.store(buffered, Ordering::SeqCst);
                calls.fetch_add(1, Ordering::SeqCst);
            })
        };
        let (sink, _remote) = BufferingSink::new(
            recorder,
            unlimited(),
            progress,
            10_000,
            None,
            Duration::from_secs(60),
        );

        sink.rows((0..500).map(row).collect()).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0, "under the row threshold");
        sink.rows((500..1000).map(row).collect()).unwrap();
        sink.rows((1000..1500).map(row).collect()).unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(reported.load(Ordering::SeqCst), 1000);
    }

    /// A buffered run as a test starts it: its sink, the remote that steers it and the statement's task.
    type StartedRun = (
        Arc<BufferingSink>,
        CursorRemote,
        tokio::task::JoinHandle<(Result<QuerySummary, DriverError>, ())>,
    );

    async fn run_fake(rows: i64, cap: usize, idle_limit: Duration) -> StartedRun {
        let (sink, remote) = BufferingSink::new(
            Arc::new(RecordingSink::default()),
            unlimited(),
            no_progress(),
            cap,
            None,
            idle_limit,
        );
        let task = tokio::spawn(execute_buffered(
            Arc::new(FakeSession::with_rows(rows, 2)),
            "select 1".into(),
            Vec::new(),
            Some(Duration::from_secs(7)),
            Arc::clone(&sink),
            (),
        ));
        (sink, remote, task)
    }

    #[tokio::test]
    async fn a_run_under_the_cap_ends_with_every_row() {
        let (sink, mut remote, task) = run_fake(5, 100, Duration::from_secs(60)).await;

        assert_eq!(remote.settled(0).await, CursorState::Finished);
        let (summary, ()) = task.await.unwrap();

        assert!(!summary.unwrap().stopped_early);
        assert_eq!(sink.take_rows().len(), 5);
        assert_eq!(sink.columns().len(), 2);
    }

    #[tokio::test]
    async fn a_run_over_the_cap_pauses_and_fetches_read_on_to_the_end() {
        let (sink, mut remote, task) = run_fake(10, 4, Duration::from_secs(60)).await;

        assert_eq!(remote.settled(0).await, CursorState::Paused(1));
        assert_eq!(sink.take_rows().len(), 4);
        assert!(remote.send(fetch(Some(4))));
        assert_eq!(remote.settled(1).await, CursorState::Paused(2));
        assert_eq!(sink.take_rows().len(), 4);
        assert!(remote.send(fetch(None)));
        assert_eq!(remote.settled(2).await, CursorState::Finished);

        assert_eq!(sink.take_rows().len(), 2);
        assert!(!task.await.unwrap().0.unwrap().stopped_early);
    }

    #[tokio::test]
    async fn closing_a_paused_run_stops_the_statement() {
        let (sink, mut remote, task) = run_fake(10, 4, Duration::from_secs(60)).await;
        remote.settled(0).await;

        remote.send(CursorCommand::Close);

        assert_eq!(remote.settled(1).await, CursorState::Finished);
        assert!(task.await.unwrap().0.unwrap().stopped_early);
        assert_eq!(sink.take_rows().len(), 4);
    }

    #[tokio::test]
    async fn a_paused_run_left_alone_closes_itself_after_the_idle_limit() {
        let (_sink, mut remote, task) = run_fake(10, 4, Duration::from_millis(20)).await;

        assert_eq!(remote.settled(0).await, CursorState::Paused(1));

        assert_eq!(remote.settled(1).await, CursorState::Finished);
        assert!(task.await.unwrap().0.unwrap().stopped_early);
    }
}
