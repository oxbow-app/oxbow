use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use tokio::net::{UnixListener, UnixStream};

/// Name of the socket the bridge connects to, inside the app data dir.
const SOCKET_FILE: &str = "mcp.sock";

/// The socket's path for this user: inside the app data dir, which only they can read.
pub fn address(data_dir: &Path) -> PathBuf {
    data_dir.join(SOCKET_FILE)
}

/// The listening socket and the user who owns its folder, the only one it accepts.
pub struct Listener {
    listener: UnixListener,
    owner: Option<u32>,
}

impl Listener {
    /// The next client of the same user. Connections from anyone else are refused here and never returned.
    pub async fn accept(&mut self) -> std::io::Result<UnixStream> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            // The socket is private already (0600 in a 0700 folder); the peer check makes sure of it.
            let peer = stream.peer_cred().map(|cred| cred.uid()).ok();
            if peer.is_some() && peer == self.owner {
                return Ok(stream);
            }
            log::warn!("the MCP server refused a connection from another user");
        }
    }
}

/// Binds `socket` in a private folder. A stale socket file left by a crash is replaced; one that another
/// running Oxbow answers on is an error.
pub async fn bind(socket: &Path) -> std::io::Result<Listener> {
    let dir = socket.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    if socket.exists() {
        if UnixStream::connect(socket).await.is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                "another Oxbow is serving MCP already",
            ));
        }
        std::fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    let owner = std::fs::metadata(dir).map(|meta| meta.uid()).ok();
    Ok(Listener { listener, owner })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn accepts_the_same_user_and_keeps_a_second_app_out() {
        let dir = tempfile::tempdir().unwrap();
        let socket = address(&dir.path().join("data"));
        let mut listener = bind(&socket).await.unwrap();

        let client = UnixStream::connect(&socket);
        let (accepted, connected) = tokio::join!(listener.accept(), client);
        assert!(accepted.is_ok() && connected.is_ok());

        let second = bind(&socket).await.err().map(|error| error.kind());
        assert_eq!(second, Some(std::io::ErrorKind::AddrInUse));
    }

    #[tokio::test]
    async fn replaces_a_stale_socket_left_by_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let socket = address(dir.path());
        drop(bind(&socket).await.unwrap());
        assert!(socket.exists(), "the file stays after the listener is gone");
        assert!(bind(&socket).await.is_ok());
    }
}
