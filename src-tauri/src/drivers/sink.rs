use futures_util::future::BoxFuture;

use crate::domain::{ColumnMeta, DriverError, Row};

/// What a sink asks of the driver after taking a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkFlow {
    /// Send the next batch.
    Continue,
    /// The consumer has all it wants: stop the statement on the server, discard the rest of the result
    /// without decoding it, and return `Ok` with `QuerySummary::stopped_early` set.
    Stop,
    /// The consumer wants no rows for now: read nothing more until [`BatchSink::resume`] says how to go on.
    /// The statement stays open on the server meanwhile, so the session can run nothing else.
    Pause,
}

/// Where a driver sends results while a statement runs. The IPC layer implements it on a Tauri `Channel`;
/// tests implement it on a `Vec`.
pub trait BatchSink: Send + Sync {
    /// Called once, before any rows.
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError>;

    /// Called once per batch. An error (the frontend went away) stops the driver and is returned from
    /// `execute`; [`SinkFlow::Stop`] ends the statement early but successfully.
    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError>;

    /// Whether the sink needs [`ColumnMeta::source`]. A driver that pays for it (an extra catalog read)
    /// fills it only when asked; one that gets it free may always fill it. The default is no.
    fn wants_sources(&self) -> bool {
        false
    }

    /// After a [`SinkFlow::Pause`], waits until the consumer wants more (`Continue`), wants nothing more
    /// (`Stop`), or wants to wait again (`Pause`). A sink that never pauses keeps the default, which stops.
    fn resume(&self) -> BoxFuture<'_, SinkFlow> {
        Box::pin(std::future::ready(SinkFlow::Stop))
    }
}

/// The flow a driver acts on: `flow` itself, or, after a pause, what [`BatchSink::resume`] answers once it
/// stops pausing.
pub async fn settle(sink: &dyn BatchSink, mut flow: SinkFlow) -> SinkFlow {
    while flow == SinkFlow::Pause {
        flow = sink.resume().await;
    }
    flow
}
