use serde::Serialize;

/// Why an SSH tunnel could not be opened. Every `kind` starts with `ssh` so it stays unique among the
/// errors a command returns.
///
/// Messages never carry the password or passphrase; the SSH library's own error text describes sockets,
/// protocol steps and key formats, never secrets.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TunnelError {
    /// The SSH server could not be reached, or dropped the connection before authentication.
    #[error("could not reach the SSH server: {message}")]
    SshUnreachable { message: String },
    /// The SSH server refused the credentials.
    #[error("the SSH server rejected the credentials: {message}")]
    SshAuthFailed { message: String },
    /// The private key file could not be read or decrypted.
    #[error("could not use the SSH key: {message}")]
    SshKey { message: String },
    /// ssh-agent was chosen but could not be used.
    #[error("could not use ssh-agent: {message}")]
    SshAgent { message: String },
    /// Neither `~/.ssh/known_hosts` nor Oxbow's own list knows this server. The UI shows the fingerprint and
    /// offers to trust `public_key` (OpenSSH format), which it sends back to `trust_ssh_host_key`.
    #[error("the SSH server {host}:{port} is not a known host ({fingerprint})")]
    SshUnknownHostKey {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
        public_key: String,
    },
    /// The server presented another key than the one recorded for it: it may be an impostor. Never
    /// trusted from the app; the user fixes the known_hosts entry if the change is legitimate.
    #[error(
        "the SSH server {host}:{port} presented a different {algorithm} host key ({fingerprint}) than the one \
         recorded for it; it may be an impostor"
    )]
    SshHostKeyMismatch {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
    },
    /// The SSH server refused, or failed, to connect to the database for the tunnel.
    #[error("the SSH server could not open a connection to {host}:{port}: {message}")]
    SshForwardRefused {
        host: String,
        port: u16,
        message: String,
    },
    /// Oxbow's list of trusted SSH host keys could not be read or written.
    #[error("could not update the trusted SSH host keys: {message}")]
    SshKnownHosts { message: String },
}
