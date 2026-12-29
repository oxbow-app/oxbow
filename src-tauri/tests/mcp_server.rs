//! The MCP server end to end: the real `oxbow-mcp` bridge, spoken to over stdio as Claude Code does, forwarding
//! to the server on a temp socket (a pipe of its own on Windows), against the PostgreSQL on `localhost:54329`
//! and the MySQL on `localhost:33069` (user, password and database `oxbow`). Run with both up:
//!
//! `cargo test --all-features --test mcp_server -- --ignored`

#![cfg(feature = "contract-tests")]

use oxbow_lib::drivers::BatchSink;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use oxbow_lib::connections::ConnectionService;
use oxbow_lib::connections::ConnectionStore;
use oxbow_lib::domain::{ConnectionConfig, EngineKind, TlsMode};
use oxbow_lib::drivers::DriverRegistry;
use oxbow_lib::drivers::mysql::MySqlConnector;
use oxbow_lib::drivers::postgres::PostgresConnector;
use oxbow_lib::mcp::{
    AccessStore, ActivityLog, ActivityResult, CallEvent, ChangeProposal, ChangesAccess,
    ConnectionAccess, HiddenColumn, HiddenObjects, HiddenTable, McpServer, McpService, QueryAccess,
    QueryDraft, run_read_only,
};
use oxbow_lib::secrets::{InMemorySecretStore, SecretStore};
use oxbow_lib::sessions::{Login, SessionServices};
use serde_json::{Value, json};

const READ_ONLY: ConnectionAccess = ConnectionAccess {
    schema: true,
    queries: QueryAccess::ReadOnly,
    changes: ChangesAccess::Off,
    editor: false,
};

const READ_WRITE: ConnectionAccess = ConnectionAccess {
    schema: true,
    queries: QueryAccess::ReadWrite,
    changes: ChangesAccess::Off,
    editor: false,
};

const BOTH_ENGINES: [&str; 2] = ["it-pg", "it-my"];

fn config(id: &str, engine: EngineKind, port: u16) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: format!("Integration {id}"),
        engine,
        host: "localhost".into(),
        port,
        user: "oxbow".into(),
        database: Some("oxbow".into()),
        tls: TlsMode::Prefer,
        ca_file: None,
        client_certificate: None,
        secret_ref: None,
        ssh: None,
        query_timeout_seconds: None,
        read_only: false,
    }
}

/// Most tests touch tables of their own. One that grants on every table of a schema, or drops what a role owns,
/// walks the other tests' tables too and fails when one is dropped under it, so it runs alone.
static SCHEMA_WIDE: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

struct Fixture {
    _dir: tempfile::TempDir,
    /// The test's turn on [`SCHEMA_WIDE`], held until the fixture goes.
    _turn: Box<dyn std::any::Any + Send>,
    server: Arc<McpServer>,
    sessions: Arc<SessionServices>,
    activity: Arc<ActivityLog>,
    /// What `propose_changes` sent to the window.
    proposals: Arc<std::sync::Mutex<Vec<ChangeProposal>>>,
    /// What `open_query` sent to the window.
    drafts: Arc<std::sync::Mutex<Vec<QueryDraft>>>,
    calls: Arc<std::sync::Mutex<Vec<CallEvent>>>,
    bridge: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Fixture {
    /// A server with `it-pg` and `it-my` shared read only, `it-hidden` saved but not shared, and the bridge
    /// started on its socket and initialized.
    async fn new() -> Self {
        Self::with_query_timeout(None).await
    }

    /// Like `new`, with `timeout` as the limit on an agent read when given.
    async fn with_query_timeout(timeout: Option<Duration>) -> Self {
        Self::start(timeout, Box::new(SCHEMA_WIDE.read().await)).await
    }

    /// Like `new`, with no other test running meanwhile.
    async fn alone() -> Self {
        Self::start(None, Box::new(SCHEMA_WIDE.write().await)).await
    }

    async fn start(timeout: Option<Duration>, turn: Box<dyn std::any::Any + Send>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let connections = Arc::new(ConnectionStore::new(dir.path().join("connections.json")));
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        // `it-my-root` is MySQL's root, for setup the `oxbow` user may not do (creating users).
        let root = ConnectionConfig {
            user: "root".into(),
            ..config("it-my-root", EngineKind::MySql, 33069)
        };
        for config in [
            config("it-pg", EngineKind::Postgres, 54329),
            config("it-my", EngineKind::MySql, 33069),
            config("it-hidden", EngineKind::Postgres, 54329),
            root,
        ] {
            ConnectionService::new(&connections, &*secrets)
                .save_connection(config, Some("oxbow"), None)
                .unwrap();
        }
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(PostgresConnector::new()));
        registry.register(Arc::new(MySqlConnector::new()));
        let sessions = Arc::new(
            SessionServices::builder(
                Arc::new(registry),
                Arc::clone(&connections),
                Arc::clone(&secrets),
            )
            .build(),
        );
        let access = AccessStore::load(dir.path().join("mcp.json")).unwrap();
        access.set_enabled(true).unwrap();
        access.set_access("it-pg", READ_ONLY).unwrap();
        access.set_access("it-my", READ_ONLY).unwrap();
        let activity = Arc::new(ActivityLog::new(dir.path().join("mcp-activity.jsonl")));
        let proposals = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = Arc::clone(&proposals);
        let mut service = McpService::new(
            Arc::clone(&sessions.pool),
            Arc::clone(&sessions.catalog),
            connections,
            Arc::new(access),
            secrets,
            Arc::clone(&activity),
        )
        .with_proposal_listener(Arc::new(move |proposal: &ChangeProposal| {
            heard.lock().unwrap().push(proposal.clone());
        }));
        let drafts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard_drafts = Arc::clone(&drafts);
        service = service.with_draft_listener(Arc::new(move |draft: &QueryDraft| {
            heard_drafts.lock().unwrap().push(draft.clone());
        }));
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard_calls = Arc::clone(&calls);
        service = service.with_call_listener(Arc::new(move |event: &CallEvent| {
            heard_calls.lock().unwrap().push(event.clone());
        }));
        if let Some(timeout) = timeout {
            service = service.with_query_timeout(timeout);
        }
        let server = Arc::new(McpServer::new(Arc::new(service)));
        let socket = endpoint(dir.path());
        tokio::spawn(Arc::clone(&server).serve(socket.clone()));
        wait_for(&socket).await;

        let mut bridge = Command::new(env!("CARGO_BIN_EXE_oxbow-mcp"))
            .arg("--socket")
            .arg(&socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = bridge.stdin.take().unwrap();
        let stdout = BufReader::new(bridge.stdout.take().unwrap());
        let mut fixture = Self {
            _dir: dir,
            _turn: turn,
            server,
            sessions,
            activity,
            proposals,
            drafts,
            calls,
            bridge,
            stdin,
            stdout,
            next_id: 1,
        };
        let init = fixture
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "integration-test", "version": "1" },
                }),
            )
            .await;
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        fixture.notify("notifications/initialized");
        fixture
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
        // Blocking reads on a runtime thread: the server runs on the others (multi-thread runtime).
        let stdout = &mut self.stdout;
        tokio::task::block_in_place(|| {
            loop {
                let mut line = String::new();
                assert!(
                    stdout.read_line(&mut line).unwrap() > 0,
                    "the bridge closed stdout"
                );
                let answer: Value = serde_json::from_str(&line).unwrap();
                if answer["id"] == json!(id) {
                    return answer;
                }
            }
        })
    }

    fn notify(&mut self, method: &str) {
        writeln!(
            self.stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "method": method })
        )
        .unwrap();
        self.stdin.flush().unwrap();
    }

    /// Calls `tool` and returns its text and whether it is an error.
    async fn call(&mut self, tool: &str, arguments: Value) -> (String, bool) {
        let answer = self
            .request(
                "tools/call",
                json!({ "name": tool, "arguments": arguments }),
            )
            .await;
        let result = &answer["result"];
        (
            result["content"][0]["text"].as_str().unwrap().to_owned(),
            result["isError"].as_bool().unwrap(),
        )
    }

    async fn query(&mut self, connection: &str, sql: &str) -> (String, bool) {
        self.call("run_query", json!({ "connection": connection, "sql": sql }))
            .await
    }

    async fn write(&mut self, connection: &str, sql: &str) -> (String, bool) {
        self.call(
            "execute_statement",
            json!({ "connection": connection, "sql": sql }),
        )
        .await
    }

    fn share(&self, connection: &str, access: ConnectionAccess) {
        self.server
            .service()
            .access()
            .set_access(connection, access)
            .unwrap();
    }

    fn hide(&self, connection: &str, hidden: HiddenObjects) {
        self.server
            .service()
            .access()
            .set_hidden(connection, hidden)
            .unwrap();
    }

    /// `table` on `connection`, fresh: rows `(1, 10)` and `(2, 20)`. Each test has its own table, as tests
    /// run in parallel.
    async fn create_writes_table(&self, connection: &str, table: &str) {
        self.admin(connection, &format!("DROP TABLE IF EXISTS {table}"))
            .await;
        self.admin(
            connection,
            &format!("CREATE TABLE {table} (id int PRIMARY KEY, v int NOT NULL CHECK (v >= 0))"),
        )
        .await;
        self.admin(
            connection,
            &format!("INSERT INTO {table} VALUES (1, 10), (2, 20)"),
        )
        .await;
    }

    /// The value of `v` in row `id` of `table`, read through `run_query`.
    async fn value_of(&mut self, connection: &str, table: &str, id: i32) -> String {
        let (text, is_error) = self
            .query(
                connection,
                &format!("SELECT v FROM {table} WHERE id = {id}"),
            )
            .await;
        assert!(!is_error, "{connection}: {text}");
        text.lines().nth(1).unwrap_or_default().to_owned()
    }

    /// Runs `sql` outside the MCP, as the test's own setup.
    async fn admin(&self, connection: &str, sql: &str) {
        let session = self.sessions.pool.open(connection).await.unwrap();
        let sink = Arc::new(oxbow_lib::drivers::contract::RecordingSink::default());
        self.sessions
            .runner
            .run(
                &session,
                sql,
                &[],
                None,
                Arc::clone(&sink) as Arc<dyn BatchSink>,
                Arc::new(|_| {}),
            )
            .await
            .unwrap_or_else(|error| panic!("{sql} failed: {error}"));
        self.sessions.pool.close(&session).await.unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.bridge.kill();
    }
}

/// Where this test's server listens: a socket in its temp dir, or on Windows a pipe name of its own, since
/// pipes have no folder and the tests run at the same time.
fn endpoint(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let _ = dir;
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        PathBuf::from(format!(
            r"\\.\pipe\oxbow-mcp-test-{}-{n}",
            std::process::id()
        ))
    }
    #[cfg(unix)]
    dir.join("mcp.sock")
}

/// Whether the server's endpoint is there yet. A pipe is looked up in the pipe listing: opening it would be a
/// client of its own.
fn listening(socket: &Path) -> bool {
    #[cfg(windows)]
    {
        std::fs::read_dir(r"\\.\pipe\").is_ok_and(|pipes| {
            pipes
                .flatten()
                .any(|pipe| Some(pipe.file_name().as_os_str()) == socket.file_name())
        })
    }
    #[cfg(unix)]
    socket.exists()
}

async fn wait_for(socket: &Path) {
    for _ in 0..100 {
        if listening(socket) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the server never created its socket");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn the_tools_are_listed_and_only_shared_connections_are_seen() {
    let mut fx = Fixture::new().await;
    let tools = fx.request("tools/list", json!({})).await;
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_connections",
            "list_tables",
            "describe_table",
            "run_query",
            "explain_query",
            "execute_statement",
            "propose_changes",
            "open_query"
        ]
    );

    let (text, is_error) = fx.call("list_connections", json!({})).await;
    assert!(!is_error);
    assert!(text.contains("it-pg") && text.contains("it-my"), "{text}");
    // No window has them open in the tests.
    assert!(text.contains("\"openInOxbow\": false"), "{text}");
    assert!(!text.contains("it-hidden"), "{text}");
    assert!(
        !text.contains("localhost"),
        "the host is not shared: {text}"
    );

    let (text, is_error) = fx.query("it-hidden", "SELECT 1").await;
    assert!(is_error);
    assert!(text.contains("No shared connection"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn reads_return_rows_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in ["it-pg", "it-my"] {
        let (text, is_error) = fx.query(connection, "SELECT 1 AS one, 'a' AS letter").await;
        assert!(!is_error, "{connection}: {text}");
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("one ("), "{connection}: {text}");
        assert_eq!(lines[1], "1\ta", "{connection}: {text}");
        assert_eq!(lines[2], "(1 row)", "{connection}: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn the_schema_tools_describe_a_table() {
    let mut fx = Fixture::new().await;
    fx.admin("it-pg", "DROP TABLE IF EXISTS mcp_people").await;
    fx.admin(
        "it-pg",
        "CREATE TABLE mcp_people (id int PRIMARY KEY, name text NOT NULL)",
    )
    .await;

    let (text, is_error) = fx
        .call(
            "list_tables",
            json!({ "connection": "it-pg", "schema": "public" }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert!(text.contains("mcp_people"), "{text}");

    let (text, is_error) = fx
        .call(
            "describe_table",
            json!({ "connection": "it-pg", "table": "mcp_people" }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert!(
        text.contains("\"name\"") && text.contains("primaryKey"),
        "{text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn writes_are_blocked_before_the_database_and_logged() {
    let mut fx = Fixture::new().await;
    for (connection, sql) in [
        ("it-pg", "DELETE FROM pg_class"),
        ("it-pg", "SELECT 1; DROP TABLE x"),
        ("it-my", "SELECT * FROM t INTO OUTFILE '/tmp/x'"),
        ("it-my", "DROP TABLE mcp_x"),
        ("it-my", "CREATE TABLE mcp_x (id int)"),
    ] {
        let (text, is_error) = fx.query(connection, sql).await;
        assert!(is_error, "{sql}: {text}");
        assert!(text.starts_with("Blocked"), "{sql}: {text}");
    }
    let entries = fx.activity.recent(10, None).unwrap();
    assert_eq!(entries.len(), 5);
    assert!(
        entries
            .iter()
            .all(|entry| entry.result == ActivityResult::Blocked)
    );
    assert_eq!(entries[0].client.as_deref(), Some("integration-test"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn explain_query_returns_a_plan_and_refuses_writes_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in ["it-pg", "it-my"] {
        let (text, is_error) = fx
            .call(
                "explain_query",
                json!({ "connection": connection, "sql": "SELECT 1 AS one" }),
            )
            .await;
        assert!(!is_error, "{connection}: {text}");
        let plan: Value = serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}"));
        assert!(plan.is_array() || plan.is_object(), "{connection}: {text}");
        assert!(!text.contains('\n'), "compact: {text}");

        for sql in [
            "DELETE FROM pg_class",
            "DROP TABLE mcp_x",
            "EXPLAIN ANALYZE SELECT 1",
        ] {
            let (text, is_error) = fx
                .call(
                    "explain_query",
                    json!({ "connection": connection, "sql": sql }),
                )
                .await;
            assert!(is_error, "{connection} {sql}: {text}");
            assert!(text.starts_with("Blocked"), "{connection} {sql}: {text}");
        }
    }
    let entries = fx.activity.recent(20, None).unwrap();
    assert_eq!(entries.len(), 8);
    assert!(entries.iter().all(|entry| entry.tool == "explain_query"));
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.result == ActivityResult::Blocked)
            .count(),
        6
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_read_that_writes_through_a_function_fails_in_the_read_only_transaction() {
    let mut fx = Fixture::new().await;
    fx.admin("it-pg", "DROP TABLE IF EXISTS mcp_written").await;
    fx.admin("it-pg", "CREATE TABLE mcp_written (id int)").await;
    fx.admin(
        "it-pg",
        "CREATE OR REPLACE FUNCTION mcp_write() RETURNS int LANGUAGE sql AS \
         $$ INSERT INTO mcp_written VALUES (1) RETURNING id $$",
    )
    .await;
    fx.admin("it-pg", "CREATE SEQUENCE IF NOT EXISTS mcp_sequence")
        .await;

    for sql in ["SELECT mcp_write()", "SELECT nextval('mcp_sequence')"] {
        let (text, is_error) = fx.query("it-pg", sql).await;
        assert!(is_error, "{sql}: {text}");
        assert!(text.contains("read-only transaction"), "{sql}: {text}");
    }
    // The session is usable afterwards: the failed transaction was rolled back.
    let (text, is_error) = fx.query("it-pg", "SELECT count(*) FROM mcp_written").await;
    assert!(!is_error, "{text}");
    assert_eq!(text.lines().nth(1), Some("0"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn rows_past_the_limit_are_cut_and_said_so() {
    let mut fx = Fixture::new().await;
    let (text, is_error) = fx
        .call(
            "run_query",
            json!({ "connection": "it-pg", "sql": "SELECT generate_series(1, 50)", "limit": 10 }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert_eq!(text.lines().count(), 12, "{text}");
    assert!(text.ends_with("raise `limit`)"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn each_call_is_told_when_it_starts_and_ends_with_the_connection_s_name() {
    let mut fx = Fixture::new().await;
    fx.calls.lock().unwrap().clear();
    let (text, is_error) = fx.query("it-pg", "SELECT 1").await;
    assert!(!is_error, "{text}");

    let calls = fx.calls.lock().unwrap().clone();
    let [CallEvent::Started(started), CallEvent::Ended { key }] = calls.as_slice() else {
        panic!("one start and one end: {calls:?}");
    };
    assert_eq!(started.tool, "run_query");
    assert_eq!(started.client.as_deref(), Some("integration-test"));
    assert_eq!(started.connection.as_deref(), Some("Integration it-pg"));
    assert_eq!(&started.key, key);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn cancelling_a_call_by_its_key_stops_its_statement_and_frees_the_session() {
    let mut fx = Fixture::new().await;
    for (connection, sleep) in [
        ("it-pg", "SELECT pg_sleep(20)"),
        ("it-my", "SELECT SLEEP(20)"),
    ] {
        fx.calls.lock().unwrap().clear();
        let server = Arc::clone(&fx.server);
        let heard = Arc::clone(&fx.calls);
        let canceller = tokio::spawn(async move {
            let key = loop {
                let started = heard.lock().unwrap().iter().find_map(|event| match event {
                    CallEvent::Started(started) => Some(started.key.clone()),
                    CallEvent::Ended { .. } => None,
                });
                if let Some(key) = started {
                    break key;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            // Past the start event, the statement still has to reach the server.
            tokio::time::sleep(Duration::from_millis(500)).await;
            server.service().cancel(&key).await;
        });
        let started = std::time::Instant::now();
        let (text, is_error) = fx.query(connection, sleep).await;
        canceller.await.unwrap();
        // MySQL's interrupted SLEEP returns 1 instead of failing; how soon it ended shows the cancel.
        if connection == "it-pg" {
            assert!(is_error, "{connection}: {text}");
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{connection}: {text}"
        );
        let (text, is_error) = fx.query(connection, "SELECT 1").await;
        assert!(!is_error, "{connection}: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn with_the_server_switch_off_the_tools_stay_listed_and_calls_say_how_to_turn_it_on() {
    let mut fx = Fixture::new().await;
    fx.server.service().access().set_enabled(false).unwrap();
    let tools = fx.request("tools/list", json!({})).await;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 8);
    let (text, is_error) = fx.query("it-pg", "SELECT 1").await;
    assert!(is_error);
    assert!(text.contains("turned off"), "{text}");
    assert!(text.contains("turn on Agents"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn the_read_transaction_refuses_writes_and_leaves_the_session_usable_in_both_engines() {
    // Straight at layer 2: the classifier (layer 1) would stop these, and MySQL cannot create a writing function
    // without the SUPER privilege, so this is how a write reaches the read-only transaction.
    let fx = Fixture::new().await;
    for (connection, create, expected) in [
        (
            "it-pg",
            "CREATE TABLE mcp_layer2 (id int)",
            "read-only transaction",
        ),
        (
            "it-my",
            "CREATE TABLE mcp_layer2 (id int)",
            "READ ONLY transaction",
        ),
    ] {
        fx.admin(connection, "DROP TABLE IF EXISTS mcp_layer2")
            .await;
        fx.admin(connection, create).await;
        let id = fx.sessions.pool.open(connection).await.unwrap();
        let exclusive = fx.sessions.pool.exclusive(&id).await.unwrap();
        let session = &*exclusive.session;
        for sql in [
            "INSERT INTO mcp_layer2 VALUES (1)",
            "UPDATE mcp_layer2 SET id = 2",
            "DELETE FROM mcp_layer2",
        ] {
            let error = run_read_only(session, sql, 10, Duration::from_secs(5))
                .await
                .expect_err(sql);
            assert!(
                error.to_string().contains(expected),
                "{connection} {sql}: {error}"
            );
        }
        // The failed transaction was rolled back: the next read works and sees an empty, intact table.
        let output = run_read_only(
            session,
            "SELECT count(*) FROM mcp_layer2",
            10,
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(output.rows.len(), 1, "{connection}");
        // DDL: PostgreSQL refuses it in the read-only transaction. MySQL does not: it commits implicitly and runs
        // the statement, so on MySQL only the classifier (layer 1, tested in `writes_are_blocked_before_the_
        // database_and_logged`) keeps a schema change from an agent.
        let ddl = run_read_only(session, "DROP TABLE mcp_layer2", 10, Duration::from_secs(5)).await;
        assert_eq!(ddl.is_err(), connection == "it-pg", "{connection}: {ddl:?}");
        drop(exclusive);
        fx.sessions.pool.close(&id).await.unwrap();
        fx.admin(connection, "DROP TABLE IF EXISTS mcp_layer2")
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn mysql_rows_past_the_limit_are_cut_and_said_so() {
    let mut fx = Fixture::new().await;
    let (text, is_error) = fx
        .call(
            "run_query",
            json!({
                "connection": "it-my",
                "sql": "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50) \
                        SELECT i FROM n",
                "limit": 10,
            }),
        )
        .await;
    assert!(!is_error, "{text}");
    assert_eq!(text.lines().count(), 12, "{text}");
    assert!(text.ends_with("raise `limit`)"), "{text}");
    // Stopping on the server leaves the session usable.
    let (text, is_error) = fx.query("it-my", "SELECT 1").await;
    assert!(!is_error, "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_slow_read_times_out_in_both_engines_and_the_session_survives() {
    let mut fx = Fixture::with_query_timeout(Some(Duration::from_secs(1))).await;
    for (connection, sql) in [
        ("it-pg", "SELECT pg_sleep(10)"),
        ("it-my", "SELECT SLEEP(10)"),
    ] {
        let started = std::time::Instant::now();
        let (text, is_error) = fx.query(connection, sql).await;
        // MySQL reports an interrupted SLEEP as a normal result, so only the time is checked there.
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "{connection} ran to the end: {text}"
        );
        if connection == "it-pg" {
            assert!(is_error, "{connection}: {text}");
        }
        let (text, is_error) = fx.query(connection, "SELECT 1").await;
        assert!(!is_error, "{connection}: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_stateless_client_discovers_the_server_and_gets_complete_results() {
    let mut fx = Fixture::new().await;
    let meta = |version: &str| {
        json!({ "_meta": {
            "io.modelcontextprotocol/protocolVersion": version,
            "io.modelcontextprotocol/clientInfo": { "name": "stateless-client", "version": "1.0" },
            "io.modelcontextprotocol/clientCapabilities": {},
        } })
    };

    let discover = fx.request("server/discover", meta("2026-07-28")).await;
    assert_eq!(discover["result"]["resultType"], "complete");
    assert_eq!(discover["result"]["supportedVersions"][0], "2026-07-28");

    let tools = fx.request("tools/list", meta("2026-07-28")).await;
    assert_eq!(tools["result"]["resultType"], "complete");
    assert!(tools["result"]["ttlMs"].is_u64());

    let mut call = meta("2026-07-28");
    call["name"] = json!("list_connections");
    call["arguments"] = json!({});
    let answer = fx.request("tools/call", call).await;
    assert_eq!(answer["result"]["resultType"], "complete");
    assert_eq!(answer["result"]["isError"], false);

    let refused = fx.request("tools/list", meta("1900-01-01")).await;
    assert_eq!(refused["error"]["code"], -32022);
    assert_eq!(refused["error"]["data"]["requested"], "1900-01-01");
}

/// One engine's SELECT-only user for the layer 3 test.
struct ReaderCase {
    connection: &'static str,
    /// Where the user is created: MySQL's `oxbow` may not create users.
    admin: &'static str,
    setup: &'static [&'static str],
    cleanup: &'static [&'static str],
    whoami: &'static str,
    reader: &'static str,
    owner: &'static str,
}

const READER_CASES: [ReaderCase; 2] = [
    ReaderCase {
        connection: "it-pg",
        admin: "it-pg",
        setup: &[
            "DROP TABLE IF EXISTS mcp_layer3",
            "DO $$ BEGIN IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'mcp_reader') THEN \
             DROP OWNED BY mcp_reader; DROP ROLE mcp_reader; END IF; END $$",
            "CREATE TABLE mcp_layer3 (id int)",
            "CREATE ROLE mcp_reader LOGIN PASSWORD 'reader-pass'",
            "GRANT SELECT ON mcp_layer3 TO mcp_reader",
        ],
        cleanup: &[
            "DROP TABLE IF EXISTS mcp_layer3",
            "DROP ROLE IF EXISTS mcp_reader",
        ],
        whoami: "SELECT current_user",
        reader: "mcp_reader",
        owner: "oxbow",
    },
    ReaderCase {
        connection: "it-my",
        admin: "it-my-root",
        setup: &[
            "DROP TABLE IF EXISTS oxbow.mcp_layer3",
            "DROP USER IF EXISTS 'mcp_reader'@'%'",
            "CREATE TABLE oxbow.mcp_layer3 (id int)",
            "CREATE USER 'mcp_reader'@'%' IDENTIFIED BY 'reader-pass'",
            "GRANT SELECT ON oxbow.mcp_layer3 TO 'mcp_reader'@'%'",
        ],
        cleanup: &[
            "DROP TABLE IF EXISTS oxbow.mcp_layer3",
            "DROP USER IF EXISTS 'mcp_reader'@'%'",
        ],
        whoami: "SELECT CURRENT_USER()",
        reader: "mcp_reader@%",
        owner: "oxbow@%",
    },
];

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_select_only_mcp_user_reads_and_the_database_itself_refuses_its_schema_changes() {
    let mut fx = Fixture::new().await;
    for case in READER_CASES {
        let connection = case.connection;
        for sql in case.setup {
            fx.admin(case.admin, sql).await;
        }
        fx.server
            .service()
            .set_user(connection, "mcp_reader".into(), "reader-pass".into())
            .await
            .unwrap();

        // Reads run as the separate user, with its own password from the secret store.
        let (text, is_error) = fx.query(connection, case.whoami).await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(
            text.lines().nth(1),
            Some(case.reader),
            "{connection}: {text}"
        );
        let (text, is_error) = fx
            .query(connection, "SELECT count(*) FROM mcp_layer3")
            .await;
        assert!(!is_error, "{connection}: {text}");

        // Past the classifier, inside the MCP's own session: on MySQL the read-only transaction lets DDL
        // through (see `the_read_transaction_refuses_writes_and_leaves_the_session_usable_in_both_engines`);
        // the user's privileges stop it.
        let mcp_session = fx
            .sessions
            .pool
            .list()
            .into_iter()
            .find(|open| open.connection_id == connection)
            .expect("the MCP session is open")
            .session_id;
        let exclusive = fx.sessions.pool.exclusive(&mcp_session).await.unwrap();
        let ddl = run_read_only(
            &*exclusive.session,
            "DROP TABLE mcp_layer3",
            10,
            Duration::from_secs(5),
        )
        .await;
        drop(exclusive);
        let error = ddl.expect_err(connection).to_string();
        if connection == "it-my" {
            assert!(error.contains("denied"), "{connection}: {error}");
        }

        // Outside any read-only transaction, with the same credentials: the database refuses on its own.
        let login = fx
            .server
            .service()
            .access()
            .settings()
            .user(connection)
            .map(|user| Login {
                user: user.user.clone(),
                secret_ref: user.secret_ref.clone(),
            });
        let direct = fx.sessions.pool.open_as(connection, login).await.unwrap();
        for sql in [
            "DROP TABLE mcp_layer3",
            "CREATE TABLE mcp_layer3_new (id int)",
        ] {
            let sink = Arc::new(oxbow_lib::drivers::contract::RecordingSink::default());
            let error = fx
                .sessions
                .runner
                .run(
                    &direct,
                    sql,
                    &[],
                    None,
                    Arc::clone(&sink) as Arc<dyn BatchSink>,
                    Arc::new(|_| {}),
                )
                .await
                .expect_err(sql)
                .to_string();
            assert!(
                error.contains("denied") || error.contains("must be owner"),
                "{connection} {sql}: {error}"
            );
        }
        fx.sessions.pool.close(&direct).await.unwrap();
        // The table survived.
        fx.admin(case.admin, "SELECT count(*) FROM mcp_layer3")
            .await;

        // Clearing the user closes the MCP session; the next call logs in as the connection's own user.
        fx.server.service().clear_user(connection).await.unwrap();
        let (text, is_error) = fx.query(connection, case.whoami).await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(
            text.lines().nth(1),
            Some(case.owner),
            "{connection}: {text}"
        );

        for sql in case.cleanup {
            fx.admin(case.admin, sql).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_created_read_only_user_becomes_the_mcp_user_and_can_only_read() {
    // It grants on every table of `public` and drops what the new role owns.
    let mut fx = Fixture::alone().await;
    // MySQL's `oxbow` user cannot create users; its root can.
    let cases = [
        (
            "it-pg",
            "it-pg",
            "DO $$ BEGIN IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'mcp_created') THEN \
             DROP OWNED BY mcp_created; DROP ROLE mcp_created; END IF; END $$",
        ),
        (
            "it-my-root",
            "it-my-root",
            "DROP USER IF EXISTS 'mcp_created'@'%'",
        ),
    ];
    for (connection, admin, drop_user) in cases {
        fx.admin(admin, drop_user).await;
        fx.share(connection, READ_ONLY);

        let preview = fx
            .server
            .service()
            .preview_read_only_user(connection, "mcp_created")
            .await
            .unwrap();
        assert!(
            preview[0].contains("'********'"),
            "{connection}: {preview:?}"
        );

        let settings = fx
            .server
            .service()
            .create_read_only_user(connection, "mcp_created")
            .await
            .unwrap();
        assert_eq!(
            settings.user(connection).map(|user| user.user.as_str()),
            Some("mcp_created")
        );
        let login = fx
            .server
            .service()
            .login_privileges(connection)
            .await
            .unwrap()
            .expect("the engine has logins");
        assert_eq!(login.user, "mcp_created", "{connection}");
        assert_eq!(login.writes_rows, Some(false), "{connection}");
        assert_eq!(login.changes_tables, Some(false), "{connection}");
        let (text, is_error) = fx.query(connection, "SELECT 1").await;
        assert!(!is_error, "{connection}: {text}");

        fx.server.service().clear_user(connection).await.unwrap();
        fx.admin(admin, drop_user).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_login_that_cannot_create_users_leaves_no_user_and_no_mcp_user() {
    let fx = Fixture::new().await;
    let error = fx
        .server
        .service()
        .create_read_only_user("it-my", "mcp_not_created")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("denied"), "{error}");
    assert!(
        fx.server
            .service()
            .access()
            .settings()
            .user("it-my")
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn the_login_check_tells_the_owner_that_writes_from_a_select_only_user() {
    let fx = Fixture::new().await;
    // Its own table and user: the other tests that use a reader run at the same time.
    let cases = READER_CASES.map(|case| ReaderCase {
        setup: if case.connection == "it-pg" {
            &[
                "DROP TABLE IF EXISTS mcp_login_check",
                "DO $$ BEGIN IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'mcp_login_reader') THEN \
                 DROP OWNED BY mcp_login_reader; DROP ROLE mcp_login_reader; END IF; END $$",
                "CREATE TABLE mcp_login_check (id int)",
                "CREATE ROLE mcp_login_reader LOGIN PASSWORD 'reader-pass'",
                "GRANT SELECT ON mcp_login_check TO mcp_login_reader",
            ]
        } else {
            &[
                "DROP TABLE IF EXISTS oxbow.mcp_login_check",
                "DROP USER IF EXISTS 'mcp_login_reader'@'%'",
                "CREATE TABLE oxbow.mcp_login_check (id int)",
                "CREATE USER 'mcp_login_reader'@'%' IDENTIFIED BY 'reader-pass'",
                "GRANT SELECT ON oxbow.mcp_login_check TO 'mcp_login_reader'@'%'",
            ]
        },
        cleanup: if case.connection == "it-pg" {
            &[
                "DROP TABLE IF EXISTS mcp_login_check",
                "DROP ROLE IF EXISTS mcp_login_reader",
            ]
        } else {
            &[
                "DROP TABLE IF EXISTS oxbow.mcp_login_check",
                "DROP USER IF EXISTS 'mcp_login_reader'@'%'",
            ]
        },
        ..case
    });
    for case in cases {
        let connection = case.connection;
        for sql in case.setup {
            fx.admin(case.admin, sql).await;
        }
        let owner = fx
            .server
            .service()
            .login_privileges(connection)
            .await
            .unwrap()
            .expect("the engine has logins");
        assert_eq!(owner.user, "oxbow", "{connection}");
        assert_eq!(owner.writes_rows, Some(true), "{connection}");
        assert_eq!(owner.changes_tables, Some(true), "{connection}");

        fx.server
            .service()
            .set_user(connection, "mcp_login_reader".into(), "reader-pass".into())
            .await
            .unwrap();
        let reader = fx
            .server
            .service()
            .login_privileges(connection)
            .await
            .unwrap()
            .expect("the engine has logins");
        assert_eq!(reader.user, "mcp_login_reader", "{connection}");
        assert_eq!(reader.writes_rows, Some(false), "{connection}");
        assert_eq!(reader.changes_tables, Some(false), "{connection}");

        fx.server.service().clear_user(connection).await.unwrap();
        for sql in case.cleanup {
            fx.admin(case.admin, sql).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn execute_statement_is_listed_while_no_connection_is_read_and_write() {
    let mut fx = Fixture::new().await;
    let tools = fx.request("tools/list", json!({})).await;
    let tool = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "execute_statement")
        .cloned()
        .expect("execute_statement is listed");
    assert_eq!(tool["annotations"]["destructiveHint"], true);
    assert_eq!(tool["annotations"]["readOnlyHint"], false);

    fx.share("it-pg", READ_WRITE);

    let (text, is_error) = fx.call("list_connections", json!({})).await;
    assert!(!is_error, "{text}");
    assert!(text.contains("readWrite"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn an_update_on_a_read_and_write_connection_changes_the_row_and_reports_the_count() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_w_update").await;
        fx.share(connection, READ_WRITE);
        let sql = "UPDATE mcp_w_update SET v = v + 1";
        let (text, is_error) = fx.write(connection, sql).await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(text, "2 rows affected. Committed.", "{connection}");
        // Committed: a new transaction sees it.
        assert_eq!(
            fx.value_of(connection, "mcp_w_update", 1).await,
            "11",
            "{connection}"
        );
        assert_eq!(
            fx.value_of(connection, "mcp_w_update", 2).await,
            "21",
            "{connection}"
        );

        let entry = fx
            .activity
            .recent(10, Some(connection))
            .unwrap()
            .into_iter()
            .find(|entry| entry.tool == "execute_statement")
            .expect("the write is logged");
        assert_eq!(entry.result, ActivityResult::Done, "{connection}");
        assert_eq!(entry.sql.as_deref(), Some(sql), "{connection}");
        assert_eq!(entry.rows, Some(2), "{connection}");

        fx.admin(connection, "DROP TABLE mcp_w_update").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn execute_statement_on_a_read_only_connection_is_blocked_and_changes_nothing() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_w_read_only").await;
        let (text, is_error) = fx
            .write(connection, "UPDATE mcp_w_read_only SET v = 99 WHERE id = 1")
            .await;
        assert!(is_error, "{connection}: {text}");
        assert!(text.starts_with("Blocked"), "{connection}: {text}");
        assert!(
            text.contains("set Queries to Read & Write"),
            "{connection}: {text}"
        );
        assert_eq!(
            fx.value_of(connection, "mcp_w_read_only", 1).await,
            "10",
            "{connection}"
        );
        let entry = &fx.activity.recent(10, Some(connection)).unwrap()[1];
        assert_eq!(entry.tool, "execute_statement");
        assert_eq!(entry.result, ActivityResult::Blocked, "{connection}");
        fx.admin(connection, "DROP TABLE mcp_w_read_only").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_protected_connection_refuses_writes_even_after_asking_for_read_and_write() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_w_protected").await;
        fx.server
            .service()
            .access()
            .set_protected(connection, true)
            .unwrap();
        fx.share(connection, READ_WRITE);

        let (text, is_error) = fx.call("list_connections", json!({})).await;
        assert!(!is_error, "{connection}: {text}");
        assert!(text.contains("\"protected\": true"), "{connection}: {text}");

        let (text, is_error) = fx
            .write(connection, "UPDATE mcp_w_protected SET v = 99 WHERE id = 1")
            .await;
        assert!(is_error, "{connection}: {text}");
        assert!(
            text.contains("is protected in Oxbow"),
            "{connection}: {text}"
        );
        assert!(!text.contains("Read & Write"), "{connection}: {text}");
        assert_eq!(
            fx.value_of(connection, "mcp_w_protected", 1).await,
            "10",
            "{connection}"
        );

        fx.server
            .service()
            .access()
            .set_protected(connection, false)
            .unwrap();
        fx.admin(connection, "DROP TABLE mcp_w_protected").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn schema_changes_and_other_statements_are_blocked_in_execute_statement() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_w_blocked").await;
        fx.share(connection, READ_WRITE);
        let blocked = [
            "DROP TABLE mcp_w_blocked",
            "CREATE TABLE mcp_w_blocked_new (id int)",
            "TRUNCATE mcp_w_blocked",
            "UPDATE mcp_w_blocked SET v = 0; DROP TABLE mcp_w_blocked",
            "DELETE FROM mcp_w_blocked WHERE id = 1 RETURNING *",
            "SELECT * FROM mcp_w_blocked",
            "LOCK TABLE mcp_w_blocked",
            "SET autocommit = 1",
            "COMMIT",
        ];
        for sql in blocked {
            let (text, is_error) = fx.write(connection, sql).await;
            assert!(is_error, "{connection} {sql}: {text}");
            assert!(text.starts_with("Blocked"), "{connection} {sql}: {text}");
            assert!(
                text.contains("INSERT, UPDATE or DELETE"),
                "{connection} {sql}: {text}"
            );
        }
        let entries = fx.activity.recent(blocked.len(), Some(connection)).unwrap();
        assert!(
            entries
                .iter()
                .all(|entry| entry.result == ActivityResult::Blocked),
            "{connection}"
        );
        // Nothing reached the database: the table and its rows are intact.
        assert_eq!(
            fx.value_of(connection, "mcp_w_blocked", 1).await,
            "10",
            "{connection}"
        );
        fx.admin(connection, "DROP TABLE mcp_w_blocked").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_failing_write_is_rolled_back_and_leaves_the_session_usable() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_w_failing").await;
        fx.share(connection, READ_WRITE);
        // Row 1 alone would pass the check; row 2 breaks it, so the whole statement is undone.
        let (text, is_error) = fx
            .write(connection, "UPDATE mcp_w_failing SET v = 15 - v")
            .await;
        assert!(is_error, "{connection}: {text}");
        assert!(
            text.starts_with("Not written, rolled back:"),
            "{connection}: {text}"
        );
        let entry = &fx.activity.recent(1, Some(connection)).unwrap()[0];
        assert_eq!(entry.result, ActivityResult::Error, "{connection}");
        assert_eq!(
            fx.value_of(connection, "mcp_w_failing", 1).await,
            "10",
            "{connection}"
        );

        let (text, is_error) = fx
            .write(connection, "INSERT INTO mcp_w_failing VALUES (1, 1)")
            .await;
        assert!(is_error, "{connection}: duplicate key: {text}");

        // The session is out of the failed transaction: the next write commits.
        let (text, is_error) = fx
            .write(connection, "DELETE FROM mcp_w_failing WHERE id = 2")
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(text, "1 row affected. Committed.", "{connection}");
        let (text, _) = fx
            .query(connection, "SELECT count(*) FROM mcp_w_failing")
            .await;
        assert_eq!(text.lines().nth(1), Some("1"), "{connection}: {text}");
        fx.admin(connection, "DROP TABLE mcp_w_failing").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_slow_write_times_out_in_both_engines_and_changes_nothing() {
    let mut fx = Fixture::with_query_timeout(Some(Duration::from_secs(1))).await;
    for (connection, sql) in [
        (
            "it-pg",
            "UPDATE mcp_w_slow SET v = 0 WHERE (SELECT true FROM pg_sleep(10))",
        ),
        // An interrupted SLEEP returns 1, so the row is not matched if MySQL goes on after the kill.
        ("it-my", "UPDATE mcp_w_slow SET v = 0 WHERE SLEEP(10) = 0"),
    ] {
        fx.create_writes_table(connection, "mcp_w_slow").await;
        fx.share(connection, READ_WRITE);
        let started = std::time::Instant::now();
        let (text, is_error) = fx.write(connection, sql).await;
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "{connection} ran to the end: {text}"
        );
        if connection == "it-pg" {
            assert!(is_error, "{connection}: {text}");
            assert!(text.contains("timed out"), "{connection}: {text}");
        }
        assert_eq!(
            fx.value_of(connection, "mcp_w_slow", 1).await,
            "10",
            "{connection}"
        );
        let (text, is_error) = fx
            .write(connection, "UPDATE mcp_w_slow SET v = 5 WHERE id = 1")
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(
            fx.value_of(connection, "mcp_w_slow", 1).await,
            "5",
            "{connection}"
        );
        fx.admin(connection, "DROP TABLE mcp_w_slow").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_write_as_an_mcp_user_without_grants_is_a_clear_tool_error() {
    // Its own user and table, apart from the layer 3 test's, as tests run in parallel.
    let cases: [(&str, &str, &[&str], &[&str]); 2] = [
        (
            "it-pg",
            "it-pg",
            &[
                "DROP TABLE IF EXISTS mcp_w_grants",
                "DO $$ BEGIN IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'mcp_w_reader') THEN \
                 DROP OWNED BY mcp_w_reader; DROP ROLE mcp_w_reader; END IF; END $$",
                "CREATE TABLE mcp_w_grants (id int)",
                "CREATE ROLE mcp_w_reader LOGIN PASSWORD 'reader-pass'",
                "GRANT SELECT ON mcp_w_grants TO mcp_w_reader",
            ],
            &[
                "DROP TABLE IF EXISTS mcp_w_grants",
                "DROP ROLE IF EXISTS mcp_w_reader",
            ],
        ),
        (
            "it-my",
            "it-my-root",
            &[
                "DROP TABLE IF EXISTS oxbow.mcp_w_grants",
                "DROP USER IF EXISTS 'mcp_w_reader'@'%'",
                "CREATE TABLE oxbow.mcp_w_grants (id int)",
                "CREATE USER 'mcp_w_reader'@'%' IDENTIFIED BY 'reader-pass'",
                "GRANT SELECT ON oxbow.mcp_w_grants TO 'mcp_w_reader'@'%'",
            ],
            &[
                "DROP TABLE IF EXISTS oxbow.mcp_w_grants",
                "DROP USER IF EXISTS 'mcp_w_reader'@'%'",
            ],
        ),
    ];
    let mut fx = Fixture::new().await;
    for (connection, admin, setup, cleanup) in cases {
        for sql in setup {
            fx.admin(admin, sql).await;
        }
        fx.share(connection, READ_WRITE);
        fx.server
            .service()
            .set_user(connection, "mcp_w_reader".into(), "reader-pass".into())
            .await
            .unwrap();

        let (text, is_error) = fx
            .write(connection, "INSERT INTO mcp_w_grants VALUES (1)")
            .await;
        assert!(is_error, "{connection}: {text}");
        assert!(
            text.starts_with("Not written, rolled back:") && text.contains("denied"),
            "{connection}: {text}"
        );
        assert!(
            text.contains("`mcp_w_reader`") && text.contains("INSERT, UPDATE and DELETE grants"),
            "{connection}: {text}"
        );
        // Reads still work in the same session.
        let (text, is_error) = fx
            .query(connection, "SELECT count(*) FROM mcp_w_grants")
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(text.lines().nth(1), Some("0"), "{connection}: {text}");

        fx.server.service().clear_user(connection).await.unwrap();
        for sql in cleanup {
            fx.admin(admin, sql).await;
        }
    }
}

/// The schema (PostgreSQL) or database (MySQL) the integration tables land in.
fn namespace_of(connection: &str) -> &'static str {
    if connection == "it-pg" {
        "public"
    } else {
        "oxbow"
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_hidden_table_is_not_listed_not_described_and_not_queried_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        let schema = namespace_of(connection);
        fx.admin(connection, "DROP TABLE IF EXISTS mcp_h_secret")
            .await;
        fx.admin(
            connection,
            "CREATE TABLE mcp_h_secret (id int PRIMARY KEY, v text)",
        )
        .await;
        fx.admin(
            connection,
            "INSERT INTO mcp_h_secret VALUES (1, 'classified')",
        )
        .await;
        fx.hide(
            connection,
            HiddenObjects {
                tables: vec![HiddenTable {
                    schema: schema.into(),
                    table: "mcp_h_secret".into(),
                }],
                columns: Vec::new(),
            },
        );

        let (text, is_error) = fx
            .call(
                "list_tables",
                json!({ "connection": connection, "schema": schema }),
            )
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert!(!text.contains("mcp_h_secret"), "{connection}: {text}");

        // As if it did not exist, with or without the schema.
        let (missing, _) = fx
            .call(
                "describe_table",
                json!({ "connection": connection, "table": "mcp_h_nothing" }),
            )
            .await;
        for arguments in [
            json!({ "connection": connection, "table": "mcp_h_secret" }),
            json!({ "connection": connection, "schema": schema, "table": "mcp_h_secret" }),
        ] {
            let (text, is_error) = fx.call("describe_table", arguments).await;
            assert!(is_error, "{connection}: {text}");
            assert_eq!(
                text,
                missing.replace("mcp_h_nothing", "mcp_h_secret"),
                "{connection}"
            );
        }

        for sql in [
            "SELECT * FROM mcp_h_secret",
            "SELECT count(*) FROM mcp_h_secret",
        ] {
            let (text, is_error) = fx.query(connection, sql).await;
            assert!(is_error, "{connection}: {sql}: {text}");
            assert!(text.starts_with("Blocked"), "{connection}: {text}");
            assert!(!text.contains("classified"), "{connection}: {text}");
        }
        let (text, is_error) = fx
            .call(
                "explain_query",
                json!({ "connection": connection, "sql": "SELECT * FROM mcp_h_secret" }),
            )
            .await;
        assert!(
            is_error && text.starts_with("Blocked"),
            "{connection}: {text}"
        );

        fx.share(connection, READ_WRITE);
        let (text, is_error) = fx.write(connection, "DELETE FROM mcp_h_secret").await;
        assert!(
            is_error && text.starts_with("Blocked"),
            "{connection}: {text}"
        );
        fx.share(connection, READ_ONLY);

        fx.hide(connection, HiddenObjects::default());
        fx.admin(connection, "DROP TABLE mcp_h_secret").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_hidden_column_is_left_out_of_describe_and_select_star_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        let schema = namespace_of(connection);
        fx.admin(connection, "DROP TABLE IF EXISTS mcp_h_people")
            .await;
        fx.admin(
            connection,
            "CREATE TABLE mcp_h_people (id int PRIMARY KEY, ssn varchar(20), name varchar(20))",
        )
        .await;
        fx.admin(
            connection,
            "INSERT INTO mcp_h_people VALUES (1, '111-22-3333', 'Ana')",
        )
        .await;
        fx.hide(
            connection,
            HiddenObjects {
                tables: Vec::new(),
                columns: vec![HiddenColumn {
                    schema: schema.into(),
                    table: "mcp_h_people".into(),
                    column: "ssn".into(),
                }],
            },
        );

        let (text, is_error) = fx
            .call(
                "describe_table",
                json!({ "connection": connection, "table": "mcp_h_people" }),
            )
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert!(text.contains("\"name\""), "{connection}: {text}");
        assert!(!text.contains("ssn"), "{connection}: {text}");

        for sql in [
            "SELECT * FROM mcp_h_people",
            "SELECT p.* FROM mcp_h_people p",
            "SELECT * FROM (SELECT * FROM mcp_h_people) AS p",
        ] {
            let (text, is_error) = fx.query(connection, sql).await;
            assert!(!is_error, "{connection}: {sql}: {text}");
            let lines: Vec<&str> = text.lines().collect();
            assert!(
                lines[0].starts_with("id (") && lines[0].contains("name ("),
                "{connection}: {sql}: {text}"
            );
            assert!(
                !text.contains("ssn") && !text.contains("111-22"),
                "{connection}: {sql}: {text}"
            );
            assert_eq!(lines[1], "1\tAna", "{connection}: {sql}");
        }

        // Named next to its table, the column is refused before the database sees the statement.
        let (text, is_error) = fx
            .query(
                connection,
                "SELECT id FROM mcp_h_people WHERE ssn LIKE '1%'",
            )
            .await;
        assert!(is_error && text.contains("`ssn`"), "{connection}: {text}");

        // A computed column cannot be traced, so the whole result is refused.
        for sql in [
            "SELECT id, upper(name) FROM mcp_h_people",
            "SELECT count(*) FROM mcp_h_people",
        ] {
            let (text, is_error) = fx.query(connection, sql).await;
            assert!(is_error, "{connection}: {sql}: {text}");
            assert!(text.contains("computed"), "{connection}: {sql}: {text}");
            assert!(!text.contains("111-22"), "{connection}: {sql}: {text}");
        }
        // Without a table with hidden columns, computed values pass.
        let (text, is_error) = fx.query(connection, "SELECT 1 + 1 AS two").await;
        assert!(!is_error, "{connection}: {text}");

        fx.share(connection, READ_WRITE);
        let (text, is_error) = fx
            .write(
                connection,
                "UPDATE mcp_h_people SET name = 'Eva' WHERE id = 1",
            )
            .await;
        assert!(is_error && text.contains("hidden"), "{connection}: {text}");
        fx.share(connection, READ_ONLY);

        fx.hide(connection, HiddenObjects::default());
        fx.admin(connection, "DROP TABLE mcp_h_people").await;
    }
}

/// Read Only queries plus proposals: proposals do not need `Read & Write`.
const READ_ONLY_WITH_REVIEW: ConnectionAccess = ConnectionAccess {
    schema: true,
    queries: QueryAccess::ReadOnly,
    changes: ChangesAccess::ReviewInOxbow,
    editor: false,
};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn propose_changes_is_listed_while_no_connection_takes_proposals() {
    let mut fx = Fixture::new().await;
    let tools = fx.request("tools/list", json!({})).await;
    let tool = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "propose_changes")
        .cloned()
        .expect("propose_changes is listed");
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    let description = tool["description"].as_str().unwrap();
    assert!(description.contains("reviews them"), "{description}");
    assert!(description.contains("At most 200"), "{description}");

    fx.share("it-pg", READ_ONLY_WITH_REVIEW);
    let (text, is_error) = fx.call("list_connections", json!({})).await;
    assert!(!is_error, "{text}");
    assert!(text.contains("reviewInOxbow"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_valid_proposal_reaches_the_window_and_leaves_the_rows_unchanged_in_both_engines() {
    let mut fx = Fixture::new().await;
    for (connection, schema) in [("it-pg", "public"), ("it-my", "oxbow")] {
        fx.create_writes_table(connection, "mcp_p_valid").await;
        fx.share(connection, READ_ONLY_WITH_REVIEW);
        let (text, is_error) = fx
            .call(
                "propose_changes",
                json!({
                    "connection": connection,
                    "table": "mcp_p_valid",
                    "changes": [
                        { "kind": "update", "key": { "id": 1 }, "set": { "v": 99 } },
                        { "kind": "insert", "values": { "id": 3, "v": 30 } },
                        { "kind": "delete", "key": { "id": 2 } },
                    ],
                }),
            )
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert!(
            text.starts_with("3 changes sent to Oxbow for review"),
            "{connection}: {text}"
        );

        let proposal = fx
            .proposals
            .lock()
            .unwrap()
            .pop()
            .expect("the window heard the proposal");
        assert_eq!(proposal.connection_id, connection);
        assert_eq!(proposal.client.as_deref(), Some("integration-test"));
        assert_eq!(proposal.database.as_deref(), Some("oxbow"));
        assert_eq!(proposal.table.schema.as_deref(), Some(schema));
        assert_eq!(proposal.table.table, "mcp_p_valid");
        assert_eq!(
            serde_json::to_value(&proposal.changes).unwrap(),
            json!([
                { "kind": "update", "key": [["id", { "type": "int", "value": 1 }]],
                  "set": [["v", { "type": "int", "value": 99 }]], "defaults": [] },
                { "kind": "insert", "values": [
                    ["id", { "type": "int", "value": 3 }], ["v", { "type": "int", "value": 30 }]] },
                { "kind": "delete", "key": [["id", { "type": "int", "value": 2 }]] },
            ]),
            "{connection}"
        );
        assert!(
            proposal.filter.as_deref().unwrap().ends_with(" IN (1, 2)"),
            "{connection}: {:?}",
            proposal.filter
        );

        // Nothing ran: the rows are as they were and the insert is not there.
        assert_eq!(fx.value_of(connection, "mcp_p_valid", 1).await, "10");
        assert_eq!(fx.value_of(connection, "mcp_p_valid", 2).await, "20");
        let (text, is_error) = fx
            .query(connection, "SELECT count(*) FROM mcp_p_valid")
            .await;
        assert!(!is_error, "{connection}: {text}");
        assert_eq!(text.lines().nth(1), Some("2"), "{connection}: {text}");

        let entry = fx
            .activity
            .recent(10, Some(connection))
            .unwrap()
            .into_iter()
            .find(|entry| entry.tool == "propose_changes")
            .expect("the proposal is logged");
        assert_eq!(entry.result, ActivityResult::Review, "{connection}");
        assert_eq!(entry.rows, Some(3), "{connection}");
        assert_eq!(entry.sql, None, "{connection}");
        let message = entry.message.unwrap();
        assert!(
            !message.contains("99"),
            "no row values in the log: {message}"
        );

        fx.admin(connection, "DROP TABLE mcp_p_valid").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn an_invalid_proposal_is_refused_and_never_reaches_the_window_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        fx.create_writes_table(connection, "mcp_p_invalid").await;
        fx.admin(connection, "DROP TABLE IF EXISTS mcp_p_keyless")
            .await;
        fx.admin(connection, "CREATE TABLE mcp_p_keyless (v int)")
            .await;

        // Not shared for proposals yet.
        let changes = json!([{ "kind": "delete", "key": { "id": 1 } }]);
        let (text, is_error) = fx
            .call(
                "propose_changes",
                json!({ "connection": connection, "table": "mcp_p_invalid", "changes": changes }),
            )
            .await;
        assert!(is_error, "{connection}: {text}");
        assert!(
            text.contains("set Changes to Review in Oxbow"),
            "{connection}: {text}"
        );

        fx.share(connection, READ_ONLY_WITH_REVIEW);
        let cases = [
            (
                "mcp_p_invalid",
                json!([{ "kind": "update", "key": { "id": 1 }, "set": { "nope": 1 } }]),
                "no column `nope`",
            ),
            (
                "mcp_p_invalid",
                json!([{ "kind": "update", "key": { "v": 10 }, "set": { "v": 1 } }]),
                "exactly the primary key `id`",
            ),
            (
                "mcp_p_invalid",
                json!([{ "kind": "insert", "values": { "id": 5, "v": "ten" } }]),
                "send a whole number",
            ),
            (
                "mcp_p_keyless",
                json!([{ "kind": "delete", "key": { "v": 1 } }]),
                "has no primary key",
            ),
            (
                "mcp_p_missing",
                json!([{ "kind": "delete", "key": { "id": 1 } }]),
                "No table or view",
            ),
        ];
        for (table, changes, expected) in cases {
            let (text, is_error) = fx
                .call(
                    "propose_changes",
                    json!({ "connection": connection, "table": table, "changes": changes }),
                )
                .await;
            assert!(is_error, "{connection} {table}: {text}");
            assert!(text.contains(expected), "{connection} {table}: {text}");
        }
        assert!(fx.proposals.lock().unwrap().is_empty(), "{connection}");
        assert_eq!(fx.value_of(connection, "mcp_p_invalid", 1).await, "10");

        fx.admin(connection, "DROP TABLE mcp_p_invalid").await;
        fx.admin(connection, "DROP TABLE mcp_p_keyless").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn a_proposal_on_a_hidden_table_or_column_is_refused_as_if_it_did_not_exist_in_both_engines()
{
    let mut fx = Fixture::new().await;
    for connection in BOTH_ENGINES {
        let schema = namespace_of(connection);
        fx.create_writes_table(connection, "mcp_p_hidden").await;
        fx.create_writes_table(connection, "mcp_p_hidden_col").await;
        fx.share(connection, READ_ONLY_WITH_REVIEW);
        fx.hide(
            connection,
            HiddenObjects {
                tables: vec![HiddenTable {
                    schema: schema.into(),
                    table: "mcp_p_hidden".into(),
                }],
                columns: vec![
                    HiddenColumn {
                        schema: schema.into(),
                        table: "mcp_p_hidden_col".into(),
                        column: "v".into(),
                    },
                    HiddenColumn {
                        schema: schema.into(),
                        table: "mcp_p_hidden_key".into(),
                        column: "id".into(),
                    },
                ],
            },
        );
        fx.create_writes_table(connection, "mcp_p_hidden_key").await;
        let delete = json!([{ "kind": "delete", "key": { "id": 1 } }]);
        let cases = [
            (
                json!({ "connection": connection, "table": "mcp_p_hidden", "changes": delete }),
                "No table or view `mcp_p_hidden`",
            ),
            (
                json!({ "connection": connection, "schema": schema, "table": "mcp_p_hidden",
                        "changes": delete }),
                "No table or view `mcp_p_hidden`",
            ),
            (
                json!({ "connection": connection, "table": "mcp_p_hidden_col",
                        "changes": [{ "kind": "update", "key": { "id": 1 }, "set": { "v": 5 } }] }),
                "no column `v`",
            ),
            (
                json!({ "connection": connection, "table": "mcp_p_hidden_key", "changes": delete }),
                "has no primary key",
            ),
            // `v` is NOT NULL without a default: an insert could only fail on Save.
            (
                json!({ "connection": connection, "table": "mcp_p_hidden_col",
                        "changes": [{ "kind": "insert", "values": { "id": 3 } }] }),
                "inserts into `mcp_p_hidden_col` cannot be proposed",
            ),
        ];
        for (arguments, expected) in cases {
            let (text, is_error) = fx.call("propose_changes", arguments).await;
            assert!(is_error, "{connection}: {text}");
            assert!(text.contains(expected), "{connection}: {text}");
            // Says nothing about hiding (the table names do contain "hidden").
            assert!(!text.contains("hide"), "{connection}: {text}");
        }
        assert!(fx.proposals.lock().unwrap().is_empty(), "{connection}");

        fx.hide(connection, HiddenObjects::default());
        for table in ["mcp_p_hidden", "mcp_p_hidden_col", "mcp_p_hidden_key"] {
            fx.admin(connection, &format!("DROP TABLE {table}")).await;
        }
    }
}

/// Read Only queries plus the editor.
const READ_ONLY_WITH_EDITOR: ConnectionAccess = ConnectionAccess {
    schema: true,
    queries: QueryAccess::ReadOnly,
    changes: ChangesAccess::Off,
    editor: true,
};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn opened_sql_reaches_the_window_and_nothing_runs_in_both_engines() {
    let mut fx = Fixture::new().await;
    for connection in ["it-pg", "it-my"] {
        fx.create_writes_table(connection, "mcp_o_open").await;
        let sql = "UPDATE mcp_o_open SET v = 0;\nDROP TABLE mcp_o_open;\nSELECT 1;";
        let arguments = json!({ "connection": connection, "sql": sql, "title": "Clean up" });

        // Not shared for the editor yet.
        let (text, is_error) = fx.call("open_query", arguments.clone()).await;
        assert!(is_error, "{connection}: {text}");
        assert!(text.contains("Open in Editor"), "{connection}: {text}");
        assert!(fx.drafts.lock().unwrap().is_empty(), "{connection}");

        fx.share(connection, READ_ONLY_WITH_EDITOR);
        let (text, is_error) = fx.call("open_query", arguments).await;
        assert!(!is_error, "{connection}: {text}");
        assert!(text.contains("Nothing ran"), "{connection}: {text}");
        assert!(
            text.contains("1 read, 1 write, 1 schema change"),
            "{connection}: {text}"
        );
        // No window has it open in the tests.
        assert!(
            text.contains("waits until the user connects"),
            "{connection}: {text}"
        );

        let draft = fx
            .drafts
            .lock()
            .unwrap()
            .pop()
            .expect("the window heard the SQL");
        assert_eq!(draft.connection_id, connection);
        assert_eq!(draft.client.as_deref(), Some("integration-test"));
        assert_eq!(draft.database.as_deref(), Some("oxbow"));
        assert_eq!(draft.title.as_deref(), Some("Clean up"));
        assert_eq!(draft.sql, sql);

        // Nothing ran: the table is still there with its rows.
        assert_eq!(fx.value_of(connection, "mcp_o_open", 1).await, "10");

        let entry = fx
            .activity
            .recent(10, Some(connection))
            .unwrap()
            .into_iter()
            .find(|entry| entry.tool == "open_query" && entry.result == ActivityResult::Review)
            .expect("the opened SQL is logged");
        assert_eq!(entry.sql.as_deref(), Some(sql), "{connection}");

        fx.admin(connection, "DROP TABLE mcp_o_open").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL on localhost:54329 and MySQL on localhost:33069 (docker compose)"]
async fn sql_naming_a_hidden_table_is_not_opened_and_a_protected_connection_never_opens_sql() {
    let mut fx = Fixture::new().await;
    fx.share("it-pg", READ_ONLY_WITH_EDITOR);
    fx.hide(
        "it-pg",
        HiddenObjects {
            tables: vec![HiddenTable {
                schema: "public".into(),
                table: "mcp_o_secret".into(),
            }],
            columns: Vec::new(),
        },
    );
    let (text, is_error) = fx
        .call(
            "open_query",
            json!({ "connection": "it-pg", "sql": "SELECT 1; DELETE FROM mcp_o_secret" }),
        )
        .await;
    assert!(is_error, "{text}");
    assert!(text.starts_with("Not opened: statement 2:"), "{text}");
    assert!(fx.drafts.lock().unwrap().is_empty());

    fx.server
        .service()
        .access()
        .set_protected("it-pg", true)
        .unwrap();
    let (text, is_error) = fx
        .call(
            "open_query",
            json!({ "connection": "it-pg", "sql": "SELECT 1" }),
        )
        .await;
    assert!(is_error, "{text}");
    assert!(text.contains("is protected"), "{text}");
    assert!(fx.drafts.lock().unwrap().is_empty());
}
