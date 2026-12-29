//! The connection to the app: its write side for the bridge's lines, and its read side, which a thread copies
//! to stdout.

use std::io::{Read, Write};
use std::path::Path;

/// Where the bridge writes the client's lines.
pub type Writer = Box<dyn Write + Send>;
/// What the app answers, read on its own thread.
pub type Reader = Box<dyn Read + Send>;

/// Connects to the app's Unix socket.
#[cfg(unix)]
pub fn open(address: &Path) -> std::io::Result<(Writer, Reader)> {
    let stream = std::os::unix::net::UnixStream::connect(address)?;
    let reader = stream.try_clone()?;
    Ok((Box::new(stream), Box::new(reader)))
}

/// Connects to the app's named pipe. Not with `std::fs::File`: Windows runs the synchronous reads and writes of
/// one pipe handle one at a time, so the read waiting for the app's next line would hold back every write.
/// Tokio opens the pipe for overlapped I/O, and `SyncIoBridge` gives its two halves back as blocking streams.
/// The app behind the pipe must run as this user: pipe names are machine-wide, so anyone could create one.
#[cfg(windows)]
pub fn open(address: &Path) -> std::io::Result<(Writer, Reader)> {
    use tokio::net::windows::named_pipe::ClientOptions;
    use tokio_util::io::SyncIoBridge;

    let runtime = runtime()?;
    let pipe = {
        let _context = runtime.enter();
        ClientOptions::new().open(address)?
    };
    oxbow_lib::mcp::check_pipe_server(&pipe)?;
    let (read, write) = tokio::io::split(pipe);
    Ok((
        Box::new(SyncIoBridge::new_with_handle(write, runtime.clone())),
        Box::new(SyncIoBridge::new_with_handle(read, runtime)),
    ))
}

/// The runtime that drives the pipe's I/O, started once, on a thread of its own: the bridge's threads only wait
/// on it (`Handle::block_on`), which cannot drive the I/O of a current-thread runtime by itself.
#[cfg(windows)]
fn runtime() -> std::io::Result<tokio::runtime::Handle> {
    use std::sync::{Mutex, PoisonError};

    static HANDLE: Mutex<Option<tokio::runtime::Handle>> = Mutex::new(None);
    let mut handle = HANDLE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(handle) = handle.as_ref() {
        return Ok(handle.clone());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let started = runtime.handle().clone();
    std::thread::spawn(move || runtime.block_on(std::future::pending::<()>()));
    *handle = Some(started.clone());
    Ok(started)
}
