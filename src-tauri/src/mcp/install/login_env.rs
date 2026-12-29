//! Environment variables as the user's login shell exports them. An app opened from the Finder gets
//! launchd's minimal environment, without what `~/.zprofile` or `~/.zshrc` export, so a client's own
//! variable (Codex's `CODEX_HOME`) is read from a shell started the way a terminal starts it. A Linux desktop
//! may start apps without the shell profile too. Windows has no login shell: every app gets the user's
//! variables from the system, so there it is the process's own.

#[cfg(unix)]
use std::io::Read as _;
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::{Child, ChildStdout, Command, Stdio};
#[cfg(unix)]
use std::sync::mpsc;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use crate::mcp::new_session::new_session;

/// Wraps the value in the shell's output, so whatever the profile prints around it is ignored.
#[cfg_attr(windows, allow(dead_code))]
const MARKER: &str = "__OXBOW_ENV__";
/// A profile that waits for input or hangs is given up on after this.
#[cfg(unix)]
const TIMEOUT: Duration = Duration::from_secs(4);
#[cfg(unix)]
const POLL: Duration = Duration::from_millis(20);

/// The shell to ask when `$SHELL` is not set: each system's default login shell.
#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
#[cfg(all(unix, not(target_os = "macos")))]
const DEFAULT_SHELL: &str = "/bin/sh";

/// `name` as Windows gives it to every process; `None` when it is unset or empty.
#[cfg(windows)]
pub fn login_shell_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// `name` (a variable name, not user input) as the user's login shell exports it; `None` when it is unset,
/// empty, or the shell fails or takes too long. Blocking: starts the shell and waits for it.
#[cfg(unix)]
pub fn login_shell_var(name: &str) -> Option<String> {
    let shell = std::env::var_os("SHELL")
        .filter(|shell| Path::new(shell).is_absolute())
        .unwrap_or_else(|| DEFAULT_SHELL.into());
    let script = format!("printf '{MARKER}%s{MARKER}' \"${name}\"");
    let mut command = Command::new(shell);
    // Login and interactive, as a terminal starts it: zsh reads `~/.zshrc` only when interactive.
    command.args(["-l", "-i", "-c", &script]);
    marked_output(command, TIMEOUT)
}

/// Runs `command` in a session of its own and returns the marked value it prints. An interactive shell wants the
/// terminal, and in a background process group of one it stops itself and that whole group, Oxbow included.
#[cfg(unix)]
fn marked_output(mut command: Command, timeout: Duration) -> Option<String> {
    new_session(&mut command);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .inspect_err(|error| log::warn!("could not start the login shell: {error}"))
        .ok()?;
    let deadline = Instant::now() + timeout;
    let output = read_until_marked(child.stdout.take()?, deadline);
    end_by(&mut child, deadline);
    marked_value(&output)
}

/// What the shell printed, up to the closing marker or the deadline. Does not wait for the end of the output: a
/// process the profile left in the background keeps it open after the shell is gone.
#[cfg(unix)]
fn read_until_marked(mut stdout: ChildStdout, deadline: Instant) -> String {
    let (chunks, received) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(read @ 1..) = stdout.read(&mut chunk) {
            if chunks.send(chunk[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut output = String::new();
    let mut bytes = Vec::new();
    while output.matches(MARKER).count() < 2 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let Ok(chunk) = received.recv_timeout(remaining) else {
            break;
        };
        bytes.extend(chunk);
        output = String::from_utf8_lossy(&bytes).into_owned();
    }
    output
}

/// Waits for the shell until the deadline, and ends what is left of its process group after that.
#[cfg(unix)]
fn end_by(child: &mut Child, deadline: Instant) {
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(POLL),
            Err(error) => {
                log::warn!("could not wait for the login shell: {error}");
                return;
            }
        }
    }
    log::warn!("the login shell took too long");
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `kill` takes no pointers. The shell leads its own session, so the group is its own, and it is
        // not reaped yet, so the id is still its.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.wait();
}

/// The text between the two markers, if it is not empty.
#[cfg_attr(windows, allow(dead_code))]
fn marked_value(output: &str) -> Option<String> {
    let (_, rest) = output.split_once(MARKER)?;
    let (value, _) = rest.split_once(MARKER)?;
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_read_between_the_markers_ignoring_what_the_profile_prints() {
        assert_eq!(
            marked_value("Welcome!\n__OXBOW_ENV__/Users/me/codex__OXBOW_ENV__"),
            Some("/Users/me/codex".into())
        );
        assert_eq!(marked_value("__OXBOW_ENV____OXBOW_ENV__"), None);
        assert_eq!(marked_value("no markers"), None);
    }

    #[cfg(unix)]
    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[cfg(unix)]
    #[test]
    fn a_process_left_in_the_background_does_not_hold_up_the_value() {
        let started = Instant::now();

        let value = marked_output(
            sh("sleep 30 & printf '__OXBOW_ENV__home__OXBOW_ENV__'"),
            Duration::from_secs(10),
        );

        assert_eq!(value.as_deref(), Some("home"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_that_hangs_is_given_up_on() {
        let started = Instant::now();

        let value = marked_output(sh("sleep 30"), Duration::from_millis(200));

        assert_eq!(value, None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
