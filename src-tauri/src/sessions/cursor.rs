//! A statement paused at the buffer cap with more rows to give: the open cursor behind "Fetch More".
//!
//! The statement stays open on the server while paused, so the session can run nothing else. Whatever else
//! needs the session closes the cursor first, and one left unused closes itself after [`CURSOR_IDLE_LIMIT`],
//! so a forgotten result never holds the server (a PostgreSQL snapshot, a SQLite read lock) for long.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{OwnedMutexGuard, mpsc, watch};
use tokio::task::JoinHandle;

use crate::domain::{DriverError, QuerySummary};

use super::query_run::BufferingSink;

/// How long a paused statement waits for the next fetch before it closes itself.
pub const CURSOR_IDLE_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Hears how many rows are buffered while a fetch runs.
pub type Progress = Arc<dyn Fn(u64) + Send + Sync>;

/// What the window asks of a paused statement.
pub enum CursorCommand {
    /// Read on: `rows` more, or every remaining row when `None`, reporting to `progress` meanwhile.
    Fetch {
        rows: Option<u64>,
        progress: Progress,
    },
    /// Stop the statement; the rows buffered so far stay.
    Close,
}

/// Where a buffered statement stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorState {
    /// Reading rows.
    Running,
    /// Paused at the cap for the `n`th time, with more rows to give.
    Paused(u64),
    /// The statement ended, read to its end, stopped or failed.
    Finished,
}

/// The window's side of a buffered statement: commands in, state out.
#[derive(Clone)]
pub struct CursorRemote {
    commands: mpsc::UnboundedSender<CursorCommand>,
    state: watch::Receiver<CursorState>,
}

/// The statement's side, held by the buffering sink.
pub struct CursorEnd {
    pub commands: tokio::sync::Mutex<mpsc::UnboundedReceiver<CursorCommand>>,
    pub state: watch::Sender<CursorState>,
}

/// A new pair of ends, starting at `Running`.
pub fn cursor_channel() -> (CursorRemote, CursorEnd) {
    let (commands_tx, commands_rx) = mpsc::unbounded_channel();
    let (state_tx, state_rx) = watch::channel(CursorState::Running);
    (
        CursorRemote {
            commands: commands_tx,
            state: state_rx,
        },
        CursorEnd {
            commands: tokio::sync::Mutex::new(commands_rx),
            state: state_tx,
        },
    )
}

impl CursorRemote {
    /// Sends `command`; false when the statement already ended.
    pub fn send(&self, command: CursorCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    /// Waits until the statement pauses for a time after the `after`th, or ends.
    pub async fn settled(&mut self, after: u64) -> CursorState {
        let state = self
            .state
            .wait_for(|state| match state {
                CursorState::Paused(pauses) => *pauses > after,
                CursorState::Finished => true,
                CursorState::Running => false,
            })
            .await;
        // The sender lives as long as the statement's task, so losing it means the statement is over.
        state.map_or(CursorState::Finished, |state| *state)
    }
}

/// Closes the cursor when dropped unless disarmed, so a run whose caller went away does not leave its
/// statement paused until the idle limit.
pub struct CloseOnDrop(Option<CursorRemote>);

impl CloseOnDrop {
    pub fn new(remote: CursorRemote) -> Self {
        Self(Some(remote))
    }

    pub fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        if let Some(remote) = self.0.take() {
            remote.send(CursorCommand::Close);
        }
    }
}

/// The statement's task gives the session's statement lock back with its outcome.
pub(super) type StatementEnd = (Result<QuerySummary, DriverError>, OwnedMutexGuard<()>);

/// A statement paused at the cap, kept so "Fetch More" reads on from where it stopped.
pub(super) struct OpenCursor {
    pub(super) result_id: String,
    pub(super) remote: CursorRemote,
    pub(super) sink: Arc<BufferingSink>,
    pub(super) task: JoinHandle<StatementEnd>,
}
