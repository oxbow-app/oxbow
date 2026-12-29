# Oxbow

Desktop database client. Today it runs on macOS, Windows and Linux with PostgreSQL, MySQL and SQLite; more engines will
follow, so never describe the product as tied to any of them. Tauri 2: Angular 22 UI in `src/`, Rust backend in
`src-tauri/`.

## Commands

- `npm run tauri dev` — run the app (starts `ng serve` on :4200 and the Rust backend)
- `npx ng build` / `npx ng test --watch=false` — frontend build and tests
- In `src-tauri/`: `cargo fmt --all --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`,
  `cargo test --all-features`
- `docker compose up -d --wait` — PostgreSQL on `localhost:54329` and MySQL on `localhost:33069` (user, password and
  database `oxbow`), and an SSH server on `localhost:22229` (user and password `oxbow`) for the tunnel tests
- In `src-tauri/`: `cargo test --all-features -- --ignored` — integration tests (driver contract and TLS modes); need
  the compose databases running

## Skills (in `.claude/skills/`)

| Working on | Load |
|---|---|
| Any Angular code | `oxbow-angular` + `angular-developer` |
| Any UI, CSS, icon, color or spacing | `oxbow-design` (tokens in `src/styles/tokens.css`) |
| Any Rust code | `oxbow-rust` |
| Reviewing Rust before merge | `rust-code-review` |

## Development setup

Run `scripts/setup-machine.sh` once per machine: it installs and wires up what cannot be versioned (uv,
graphify and its git hooks, the first graph build, npm dependencies). Nothing machine- or person-specific goes
into the repo: no absolute paths, no local usernames, no personal config. Tools are found on the `PATH`; if one
is missing, point to the setup script instead of hard-coding where it lives.

## Rules for every change

- The frontend talks to Rust only through typed IPC services, in `src/app/core/ipc/` or a feature's `ipc/` folder; no `invoke()` in components.
- Driver crate types never leave `src-tauri/src/drivers/<engine>/`.
- Run the quality gates of the side you touched before saying a change is done.
- Commit titles follow Conventional Commits: `type(scope): imperative summary in lower case`. Types: `feat`
  (something the user notices), `fix`, `perf`, `refactor`, `test`, `docs` (READMEs, skills, agent instructions), `build` (build,
  signing, dependencies), `chore` (the rest, and `chore(release): X.Y.Z`). The scope is optional and names the
  area (`editor`, `grid`, `diagram`, `sidebar`, `mcp`, `ddl`, `import`, `export`, `ssh`, `updater`, `release`) or
  an engine (`mysql`, `postgres`). A breaking change (a stored file format, the app identifier) adds `!` after the
  type. The body still says why, in sentences. Split commits by type rather than mixing a `feat` with a `fix`.
- Agent-facing files (skills, CLAUDE.md, code comments) are in English.

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

Rules:
- When graphify-out/graph.json exists, run `graphify query "<question>"` before your first grep, search or source-file read for a codebase question, and put this rule in every subagent prompt that explores code. Read raw files only for lines the graph or an earlier read already located. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- In Oxbow the graph does not see the Angular↔Rust IPC (commands are string names such as `'save_connection'`), so `path` never crosses that boundary: grep the command name instead. `graphify-out/` is not committed; the git hooks rebuild it.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
