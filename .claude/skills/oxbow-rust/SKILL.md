---
name: oxbow-rust
description: Oxbow's Rust conventions for the Tauri backend in src-tauri — architecture (Tauri commands, services, the driver traits every engine implements), error handling, async, IPC streaming, secrets and tests. Use whenever writing, refactoring or reviewing Rust in Oxbow; use rust-code-review for the pre-merge checklist.
---

# Oxbow — Rust conventions

Rust edition 2024, Tauri 2, tokio. Drivers: `tokio-postgres`, `mysql_async` and `rusqlite`. A client runs
arbitrary queries with types it does not know in advance, and these crates expose the raw types and values.
General Rust practice comes from Apollo GraphQL's handbook (https://github.com/apollographql/rust-best-practices);
the review checklist is in `rust-code-review`. Where this file and Apollo disagree, this file wins.

Quality gates before calling any Rust work done (run in `src-tauri/`):
```
cargo fmt --all --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features
```

## Layout

```
src-tauri/src/
  <domain>/      Code is grouped by domain. A domain holds its commands.rs (Tauri #[command] functions: thin, no
                 SQL, no driver types), its service.rs (use cases that depend on traits, not engines) and its types.
  commands/      Only what commands share: CommandError, the query stream, the wire fixtures.
  sessions/      Live sessions, one service per job, built together by SessionServices::builder: SessionConnector
                 (logging in), SessionPool (open sessions and their lifecycle), StatementRunner (running statements,
                 buffered results), TableReader (browsing and counting tables), CatalogReader (schema reads) and
                 TransactionControl (manual commit). A use case takes only the services it calls; state kept per
                 session implements SessionResource so the pool releases it on close.
  history/       The query history.
  drivers/
    mod.rs       The driver traits and the registry.
    postgres/    Everything tokio-postgres. Nothing outside this folder imports tokio_postgres.
    mysql/       Everything mysql_async. Nothing outside this folder imports mysql_async.
  domain/        Engine-neutral types: Cell, ColumnMeta, SchemaTree, QueryBatch, DriverError.
  dialects/      The one place that puts each engine's SQL dialect together (EngineDialect): every feature
                 defines the trait for its part (DdlDialect, ImportDialect...) and implements it per engine.
  secrets/       The system credential store (Keychain on macOS).
  connections/   Saved connections (one JSON file). saved_queries/ is the same shape for named scripts.
  sql/           Pure SQL text work: splitting scripts, classifying a statement (read, write, schema change).
  edits/         Pending grid edits to parameterized SQL. Pure, no driver types.
  export/        One Exporter per file format, fed rows one by one; ExportSink streams a run into a file.
  tunnel/        SSH tunnels. Everything russh lives here; the rest sees SshTunnel, KnownHosts, TunnelError.
  mcp/           The MCP server. See "MCP" below.
  bin/oxbow-mcp.rs  The stdio bridge MCP clients launch. Forwards lines to the app's socket, nothing else.
```
One crate with modules. Split into workspace crates (`oxbow-domain`, `oxbow-drivers`) only when compile times or
boundaries demand it.

## Design principles

**One responsibility each.**
- A Tauri command parses its arguments, calls one service, and maps the result or error for the frontend. Nothing more.
- A service implements one use case. A driver module talks to one engine. `domain/` holds data, not I/O.
- If a function needs "and" to describe it, split it.

**A new engine adds code, it does not edit the rest.**
- Adding an engine means adding a `drivers/<engine>/` module that implements the driver traits and registering it
  once, plus one implementation of each feature's dialect trait and one `EngineDialect` in `dialects/`. The struct
  makes the compiler list every part that is missing.
- No `match engine_kind { Postgres => ..., MySql => ... }` outside the registry and `dialects/`. SQL that differs per
  engine is a method of the feature's dialect trait, reached with `engine_dialect(engine)`; a fact about the engine
  itself (its database is a file) is a method of `EngineKind`.

**Drivers are interchangeable.**
- Every driver honors the same contract: batches arrive in order, `cancel` is idempotent and safe after completion,
  errors map to the same `DriverError` variants, the same SQL type maps to the same `Cell` variant.
- One shared contract test suite (`tests/driver_contract.rs`) runs against every driver in Docker. When a
  caller needs a special case for one driver, fix the driver.

**Small traits.**
- One trait per capability instead of a single large one:
  ```rust
  trait Connector        { async fn connect(&self, cfg: &ConnectionConfig) -> Result<Box<dyn Session>, DriverError>; }
  trait QueryExecutor    { async fn execute(&self, sql: &str, sink: BatchSink) -> Result<QuerySummary, DriverError>; }
  trait QueryCanceller   { async fn cancel(&self) -> Result<(), DriverError>; }
  trait SchemaIntrospector { async fn schema(&self) -> Result<SchemaTree, DriverError>; }
  trait Session: QueryExecutor + QueryCanceller + SchemaIntrospector + Send + Sync {}
  ```
  (Sketch of the shape; the real traits, and the smaller ones added since, are in `drivers/mod.rs`.)
- A future engine without schemas (Redis) implements only what it supports; callers ask for the trait they need.

**Services depend on traits, not on driver crates.**
- Services take `Arc<dyn Session>` / trait objects, never `tokio_postgres::Client` or `mysql_async::Conn`.
- Driver crate types (`Row`, `Value`, `Type`) are converted to `domain` types inside the driver module and never
  leak out. The frontend contract (`serde` structs) depends on `domain`, never on driver crates.
- Shared state (connection registry, secrets) is injected through Tauri managed state (`app.manage(...)`), not globals.

Keep it light: no trait with a single implementation "for the future", no layers that only forward calls.
Traits exist where substitution is real (engines, secrets store for tests).

## Errors

- `thiserror` enums in `domain`/`drivers` (`DriverError`, `ServiceError`). No `anyhow` in library code;
  `anyhow` is acceptable only in `main`/setup.
- Errors sent to the frontend are a `serde`-serialized enum with a stable `kind` and a human message. Never send raw
  driver error text without mapping, and never include credentials or full connection strings.
- No `unwrap`/`expect`/`panic!` in shipping code. `expect` only for proven invariants, with a message stating the
  invariant. Tests may unwrap.
- Never swallow an `Err`; if recovering, log the root cause.

## Control flow and style

- **Guard clauses**: invalid or edge cases first. Prefer `let ... else { return ... }` and `?` for early exits; no
  arrow code. (This overrides Apollo's "prefer if/else over early return".)
- Borrow by default (`&str`, `&[T]` in signatures); clone only when ownership is needed, never in a per-row hot path.
- Iterator chains for pure transformations, `for` loops for control flow or side effects.
- `dyn Trait` for engine dispatch (chosen at runtime); generics where the type is known at compile time.
- Imports grouped: std, external crates, `crate::`. Comments explain why, not what. `#[expect(...)]` with a reason
  instead of `#[allow(...)]`.

## Async, IPC and performance

- Everything I/O is async on tokio. Never block the async runtime (no `std::thread::sleep`, no sync DB calls).
- Results stream to the frontend through a Tauri `Channel` in batches (start around 500 rows, tune by measurement).
  Never collect a full result set before sending.
- Each running query has a cancellation handle; closing a tab or pressing Stop cancels on the server
  (`pg_cancel_backend` via the cancel token / `KILL QUERY` for MySQL), not just in the UI.
- Optimize only with measurements (release build, a benchmark or a profile).

## Secrets

- Passwords and SSH keys live in the system credential store behind a `SecretStore` trait (fake in tests):
  `keyring-core` plus one native store crate per platform (`apple-native-keyring-store` for the macOS Keychain).
- Saved connection files hold a keychain reference, never the secret.
- Never log a config struct that can contain a secret; implement `Debug` manually to redact it.
- A credential-store read can show a system dialog and wait for the user: call the store inside `spawn_blocking`, and never
  hold a lock across it.

## MCP

- The app does the work; the `oxbow-mcp` bridge only forwards lines between stdio and the Unix socket. The
  bridge never reads secrets or config files, and its stdout carries MCP messages only (logs to stderr).
- Layers: `protocol.rs` (JSON-RPC, no I/O) → `server.rs` (socket, moves messages) → `service/` (tools,
  permissions, sessions, limits, activity). New tools go in the service, never in the transport: a read tool in
  `service/read_tools.rs`, one that changes something or hands it to the user in `service/write_tools.rs`, and
  its definition in `service/definitions.rs`.
- Sharing lives in `mcp.json` (`access.rs`), apart from `connections.json`. Check it on every call.
- An agent read is classified first (`sql/classify.rs`), then runs in its own read-only transaction that is
  always rolled back, with a row cap and a timeout (`read_query.rs`). Test it on every engine.
- Tool output is compact text with a size budget (`format.rs`): every character lands in the model's context.
- The activity log (`activity.rs`) holds the SQL, the outcome and counts, never row data or secrets.
- Registering with a client (`install/`) writes to the user's own client config, never into a repo.

## Tests

- Unit tests next to the code for type mapping (`SQL type -> Cell`) and SQL generation (UPDATE/INSERT/DELETE from
  grid edits). Grid edit SQL must be tested for primary-key `WHERE` clauses on every engine.
- Integration tests against MySQL and PostgreSQL in Docker (`docker compose`), including the driver contract suite.
- One behavior per test, sentence-like names (`cancel_after_completion_is_a_no_op`).
