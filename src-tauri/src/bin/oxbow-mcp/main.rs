//! `oxbow-mcp`: the stdio MCP server clients launch. It only forwards lines between stdio and the endpoint of
//! the running Oxbow app (a Unix socket, or a named pipe on Windows), which does the work (see `src/mcp/`). It
//! never reads secrets or the config files.
//!
//! Usage: `oxbow-mcp --socket <address>`; Oxbow's Settings registers it with the address filled in. Logs go to
//! stderr: stdout carries MCP messages only.
//!
//! When the app is not running, the bridge opens the Oxbow it was installed with and waits for the endpoint
//! (`launcher`). A development build opens nothing: `tauri dev` runs the app.

mod launcher;
mod transport;

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use launcher::Launcher;

/// The id of an `initialize` the bridge sends again after reconnecting; its answer is not forwarded.
const REPLAY_ID: &str = "oxbow-bridge-replay";

/// How long to wait for the endpoint after opening the app: a cold start, under a client's request timeout.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// How long an open app may stay silent after an `initialize`, which it answers at once when it works.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
const NOT_ANSWERING: &str = "Oxbow is open, but it did not answer. Close Oxbow and try again.";

fn main() {
    let Some(socket) = socket_path() else {
        eprintln!("oxbow-mcp: pass the app's address: oxbow-mcp --socket <address>");
        std::process::exit(2);
    };
    let stdout = Arc::new(Mutex::new(std::io::stdout()));
    let mut connection: Option<transport::Writer> = None;
    // The client's `initialize`, sent again to a restarted app so it knows the client's name.
    let mut initialize: Option<Value> = None;
    let mut launcher = Launcher::new();
    let heard = Arc::new(AtomicBool::new(false));

    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let message: Option<Value> = serde_json::from_str(&line).ok();
        let is_initialize = message
            .as_ref()
            .and_then(|message| message.get("method"))
            .and_then(Value::as_str)
            == Some("initialize");
        if is_initialize {
            initialize = message.clone();
        }

        // A write to an app that quit fails; one new connection is tried before giving up on the line.
        let mut sent = false;
        for _ in 0..2 {
            if connection.is_none() {
                let replay = initialize.as_ref().filter(|_| !is_initialize);
                connection = connect(&socket, &stdout, &heard, replay);
                if connection.is_none() && launcher.launch() {
                    let deadline = Instant::now() + START_TIMEOUT;
                    while connection.is_none() && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(200));
                        connection = connect(&socket, &stdout, &heard, replay);
                    }
                }
            }
            let Some(stream) = connection.as_mut() else {
                break;
            };
            if writeln!(stream, "{line}").is_ok() {
                sent = true;
                break;
            }
            connection = None;
        }
        if sent
            && is_initialize
            && let Some(id) = message.as_ref().and_then(|message| message.get("id"))
        {
            heard.store(false, Ordering::SeqCst);
            report_silence(&stdout, &heard, id.clone());
        }
        if !sent && let Some(id) = message.as_ref().and_then(|message| message.get("id")) {
            write_line(
                &stdout,
                &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": launcher.failure() } })
                    .to_string(),
            );
        }
    }
}

/// Answers the `initialize` with `id` with an error if the app says nothing in time, so that a client is told
/// instead of left waiting: a socket that accepts does not mean an app that works.
fn report_silence(stdout: &Arc<Mutex<std::io::Stdout>>, heard: &Arc<AtomicBool>, id: Value) {
    let stdout = Arc::clone(stdout);
    let heard = Arc::clone(heard);
    thread::spawn(move || {
        thread::sleep(ANSWER_TIMEOUT);
        if !heard.load(Ordering::SeqCst) {
            write_line(
                &stdout,
                &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": NOT_ANSWERING } })
                    .to_string(),
            );
        }
    });
}

/// Connects to the app and starts copying its lines to stdout, noting in `heard` that it spoke. `replay` is an
/// earlier `initialize` to send first, when this is a reconnection.
fn connect(
    socket: &Path,
    stdout: &Arc<Mutex<std::io::Stdout>>,
    heard: &Arc<AtomicBool>,
    replay: Option<&Value>,
) -> Option<transport::Writer> {
    let (mut stream, reader) = transport::open(socket).ok()?;
    if let Some(initialize) = replay {
        let mut initialize = initialize.clone();
        initialize["id"] = json!(REPLAY_ID);
        writeln!(stream, "{initialize}").ok()?;
        writeln!(
            stream,
            "{}",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
        )
        .ok()?;
    }
    let stdout = Arc::clone(stdout);
    let heard = Arc::clone(heard);
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else {
                break;
            };
            heard.store(true, Ordering::SeqCst);
            if is_replay_answer(&line) {
                continue;
            }
            write_line(&stdout, &line);
        }
    });
    Some(stream)
}

fn is_replay_answer(line: &str) -> bool {
    line.contains(REPLAY_ID)
        && serde_json::from_str::<Value>(line)
            .is_ok_and(|message| message.get("id") == Some(&json!(REPLAY_ID)))
}

fn write_line(stdout: &Mutex<std::io::Stdout>, line: &str) {
    let mut stdout = stdout.lock().unwrap_or_else(PoisonError::into_inner);
    if writeln!(stdout, "{line}")
        .and_then(|()| stdout.flush())
        .is_err()
    {
        // The client closed stdout: it is gone, and so is the reason to run.
        std::process::exit(0);
    }
}

fn socket_path() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--socket" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}
