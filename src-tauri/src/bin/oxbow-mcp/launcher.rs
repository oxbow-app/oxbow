//! Opening the app when the bridge finds it not running: the `Oxbow.app` the bridge lives in on macOS, the
//! `Oxbow` executable next to it on Windows and Linux (from an AppImage, a link to it: `mcp/appimage_bridge.rs`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const NOT_RUNNING: &str = "Oxbow is not running. Ask the user to open Oxbow, then try again.";
const NOT_STARTED: &str = "Oxbow was opened but did not answer in time. Try again in a moment; if it keeps failing, ask the user to \
     open Oxbow.";

/// Opening the app again sooner than this would only stack waits while it is still starting or failed to.
const RELAUNCH_AFTER: Duration = Duration::from_secs(60);

/// Opens the app the bridge was installed with, at most once per `RELAUNCH_AFTER`.
pub struct Launcher {
    app: Option<PathBuf>,
    last: Option<Instant>,
}

impl Launcher {
    pub fn new() -> Self {
        let app = std::env::current_exe()
            .ok()
            .and_then(|exe| app_to_open(&exe));
        Self { app, last: None }
    }

    /// Opens the app; false when there is none to open or it was opened too recently.
    pub fn launch(&mut self) -> bool {
        let Some(app) = &self.app else {
            return false;
        };
        if self
            .last
            .is_some_and(|last| last.elapsed() < RELAUNCH_AFTER)
        {
            return false;
        }
        self.last = Some(Instant::now());
        match open_app(app) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("oxbow-mcp: could not open {}: {error}", app.display());
                false
            }
        }
    }

    /// Why a line could not reach the app.
    pub fn failure(&self) -> &'static str {
        if self.last.is_some() {
            NOT_STARTED
        } else {
            NOT_RUNNING
        }
    }
}

/// The `.app` that contains `exe` as `<name>.app/Contents/MacOS/<exe>`. A bridge outside an app bundle (a dev
/// build in `target/`) has none.
#[cfg(target_os = "macos")]
fn app_to_open(exe: &Path) -> Option<PathBuf> {
    app_bundle(exe).map(Path::to_path_buf)
}

#[cfg(target_os = "macos")]
fn app_bundle(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app";
    is_bundle.then_some(app)
}

/// The app executable installed next to the bridge. A development build opens nothing, although `target/`
/// holds an `Oxbow` too: without `tauri dev` it would show an empty window.
#[cfg(not(target_os = "macos"))]
fn app_to_open(exe: &Path) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        return None;
    }
    let app = exe.with_file_name(format!("Oxbow{}", std::env::consts::EXE_SUFFIX));
    app.is_file().then_some(app)
}

/// Opens the app in the background (`open -g`), without taking the focus from the agent's window.
#[cfg(target_os = "macos")]
fn open_app(app: &Path) -> std::io::Result<()> {
    let status = std::process::Command::new("open")
        .arg("-g")
        .arg(app)
        .status()?;
    if status.success() {
        return Ok(());
    }
    Err(std::io::Error::other(format!("open exited with {status}")))
}

/// Starts the app as a process of its own: no stdio from the agent (which speaks MCP on it), and its own
/// session, so it outlives the bridge and the agent that launched it, and any terminal they run in.
#[cfg(unix)]
#[cfg(not(target_os = "macos"))]
fn open_app(app: &Path) -> std::io::Result<()> {
    let mut command = detached(app);
    oxbow_lib::mcp::new_session::new_session(&mut command);
    command.spawn().map(drop)
}

/// Starts the app as a process of its own, as on Linux. Some agents run their MCP servers in a job object that
/// ends every process in it when the agent quits; the app breaks away from it where the job allows that.
#[cfg(windows)]
fn open_app(app: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt as _;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    detached(app)
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        .or_else(|_| detached(app).creation_flags(flags).spawn())
        .map(drop)
}

#[cfg(not(target_os = "macos"))]
fn detached(app: &Path) -> std::process::Command {
    use std::process::Stdio;
    let mut command = std::process::Command::new(app);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_bridge_inside_an_app_bundle_finds_it() {
        let exe = Path::new("/Applications/Oxbow.app/Contents/MacOS/oxbow-mcp");
        assert_eq!(app_bundle(exe), Some(Path::new("/Applications/Oxbow.app")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_dev_bridge_has_no_bundle() {
        assert_eq!(
            app_bundle(Path::new("/repo/src-tauri/target/debug/oxbow-mcp")),
            None
        );
        assert_eq!(app_bundle(Path::new("/x/Contents/MacOS/oxbow-mcp")), None);
        assert_eq!(app_bundle(Path::new("oxbow-mcp")), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_dev_bridge_opens_nothing() {
        assert_eq!(
            app_to_open(Path::new("/repo/src-tauri/target/debug/oxbow-mcp")),
            None
        );
    }

    #[test]
    fn the_failure_says_whether_the_app_was_opened() {
        let mut launcher = Launcher {
            app: None,
            last: None,
        };
        assert_eq!(launcher.failure(), NOT_RUNNING);
        assert!(!launcher.launch(), "no app, nothing to open");
        launcher.last = Some(Instant::now());
        assert_eq!(launcher.failure(), NOT_STARTED);
    }
}
