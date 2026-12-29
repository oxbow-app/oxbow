use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::io::AsRawHandle as _;
use std::path::{Path, PathBuf};

use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;

use super::user_sid;

/// The pipe's name for this user. Pipes live in one machine-wide namespace, not in a folder, so the name
/// carries the user name: another user's Oxbow gets its own pipe. A stable name, not one derived from the
/// data dir, because agents keep it in their config across Oxbow updates.
pub fn address(_data_dir: &Path) -> PathBuf {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_owned());
    PathBuf::from(format!(r"\\.\pipe\dev.oxbow.desktop-mcp-{user}"))
}

/// The pipe instance waiting for the next client. A named pipe serves one client per instance, so each
/// accepted client leaves a fresh instance in its place.
pub struct Listener {
    name: OsString,
    next: NamedPipeServer,
}

impl Listener {
    /// The next client. Remote clients (over SMB) are refused by the pipe itself.
    pub async fn accept(&mut self) -> std::io::Result<NamedPipeServer> {
        let connected = self.next.connect().await;
        let fresh = instance(&self.name, false)?;
        let client = std::mem::replace(&mut self.next, fresh);
        // A client that left before the connection completed: its instance is dropped, the fresh one waits.
        connected.map(|()| client)
    }
}

/// Creates the pipe. Being the first instance fails when another running Oxbow (or anything else) already
/// owns the name, like a socket another Oxbow answers on.
pub async fn bind(name: &Path) -> std::io::Result<Listener> {
    let name = name.as_os_str().to_owned();
    let next = instance(&name, true)?;
    Ok(Listener { name, next })
}

/// Fails unless the app behind `pipe` runs as this same user. Pipe names are machine-wide: while Oxbow is
/// closed, another user could create this one first and answer in its place. On macOS and Linux the socket
/// sits in a folder only the user can enter, so nobody else can take its name.
pub fn check_server(pipe: &NamedPipeClient) -> io::Result<()> {
    let mut pid = 0u32;
    // SAFETY: the handle belongs to `pipe`, alive for this call; `pid` is a valid place for the answer.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if user_sid::of_process(pid)? != user_sid::current()? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the MCP pipe is served by another user's process, not by this user's Oxbow",
        ));
    }
    Ok(())
}

/// A pipe instance only this user can open: Windows gives a pipe default permissions that let other users of
/// the machine read it, so each instance gets its own, with one entry for the current user.
fn instance(name: &OsString, first: bool) -> io::Result<NamedPipeServer> {
    let descriptor = PrivateDescriptor::for_current_user()?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: `attributes` and the descriptor it points to are alive until the pipe is created.
    unsafe {
        options.create_with_security_attributes_raw(name, (&raw mut attributes).cast::<c_void>())
    }
}

/// A security descriptor whose only access entry is full access for the current user, and no inherited ones
/// (`P`). Freed when dropped.
struct PrivateDescriptor(PSECURITY_DESCRIPTOR);

impl PrivateDescriptor {
    fn for_current_user() -> io::Result<Self> {
        let sddl = format!("D:P(A;;GA;;;{})", user_sid::current()?);
        let wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `wide` is NUL-terminated and alive for the call; the call allocates `descriptor`, freed in Drop.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for PrivateDescriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor came from ConvertStringSecurityDescriptorToSecurityDescriptorW, which asks for
        // LocalFree, and is freed only here.
        unsafe { LocalFree(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use tokio::net::windows::named_pipe::ClientOptions;

    use super::*;

    /// A name of its own per test: the tests run at the same time, in one process.
    fn test_name(test: &str) -> PathBuf {
        PathBuf::from(format!(
            r"\\.\pipe\oxbow-endpoint-{test}-{}",
            std::process::id()
        ))
    }

    #[tokio::test]
    async fn the_same_user_connects_and_finds_its_own_app() {
        let name = test_name("same-user");
        let mut listener = bind(&name).await.unwrap();

        let client = ClientOptions::new().open(&name).unwrap();
        listener.accept().await.unwrap();

        check_server(&client).unwrap();
    }

    #[tokio::test]
    async fn a_second_app_cannot_take_the_name() {
        let name = test_name("second-app");
        let _first = bind(&name).await.unwrap();

        assert!(bind(&name).await.is_err());
    }
}
