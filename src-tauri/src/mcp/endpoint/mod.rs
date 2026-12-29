//! Where the `oxbow-mcp` bridge reaches the app: a Unix socket in the app data dir on macOS and Linux, a named
//! pipe on Windows. Each accepted connection is one MCP client; the server reads and writes it the same way on
//! every platform.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod user_sid;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{address, bind};
#[cfg(windows)]
pub use windows::{address, bind, check_server};
