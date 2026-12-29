//! The real `oxbow-mcp` bridge against an app that accepts the connection and never answers: the client is told,
//! instead of left waiting.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

#[test]
fn an_app_that_does_not_answer_is_reported_to_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mcp.sock");
    let listener = UnixListener::bind(&socket).unwrap();

    let mut bridge = Command::new(env!("CARGO_BIN_EXE_oxbow-mcp"))
        .arg("--socket")
        .arg(&socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = bridge.stdin.take().unwrap();
    let initialize = json!({ "jsonrpc": "2.0", "id": 7, "method": "initialize", "params": {} });
    writeln!(stdin, "{initialize}").unwrap();
    let (_silent_app, _) = listener.accept().unwrap();

    let mut line = String::new();
    BufReader::new(bridge.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    bridge.kill().unwrap();
    bridge.wait().unwrap();

    let reply: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(reply["id"], 7);
    assert_eq!(reply["error"]["code"], -32000);
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("did not answer")
    );
}
