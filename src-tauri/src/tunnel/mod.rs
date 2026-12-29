//! SSH tunnels to databases behind a bastion. Everything russh lives here; the rest of the app sees
//! [`SshTunnel`] (a local address to connect to), [`KnownHosts`] and [`TunnelError`].
//!
//! The session service opens a tunnel per database session when the connection has `ssh` set, connects the
//! driver to the tunnel's local port, and drops the tunnel with the session.

mod error;
mod known_hosts;
mod ssh;

pub use error::TunnelError;
pub use known_hosts::{HostKeyStatus, KnownHosts};
pub use ssh::SshTunnel;
