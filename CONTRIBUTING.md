# Contributing to Oxbow

Thanks for wanting to help. Bug reports and feature requests go to
[Issues](https://github.com/oxbow-app/oxbow/issues). For anything bigger than a small fix, open an issue before
writing the code, so we agree on the approach and your time is not wasted.

Everyone who takes part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Requirements

| Tool | Version | Used for |
|---|---|---|
| macOS + Xcode Command Line Tools | `xcode-select --install` | Building the Tauri app |
| [Homebrew](https://brew.sh) | any | Installing `uv` (setup script) |
| [Rust](https://rustup.rs) | 1.90 or newer | The backend |
| [Node.js](https://nodejs.org) | 22.22+, 24.15+ or 26+ (Angular 22's range; 24 LTS recommended) | The UI and its tooling |
| [Docker](https://www.docker.com) | any | Local databases for integration tests (optional for UI work) |

## Setup

```bash
git clone https://github.com/oxbow-app/oxbow.git
cd oxbow
./scripts/setup-machine.sh
```

The script is safe to run again. It checks the requirements above, then installs and wires up what does not live
in the repo:

1. **uv**, which installs graphify with its own Python (macOS ships 3.9; graphify needs 3.10+).
2. **[graphify](https://github.com/Graphify-Labs/graphify)**, a graph of the code to look up how its parts
   connect, and `~/.local/bin` on your `PATH`.
3. **graphify's git hooks**, which rebuild the graph after each commit, checkout, merge and pull.
4. **The first graph build** in `graphify-out/` (code only, offline, a few seconds; not versioned).
5. **npm dependencies.**

Afterwards, open a new terminal so the `PATH` change applies.

The script is for macOS, where Oxbow is developed. On Linux or Windows, install
[Tauri's prerequisites](https://tauri.app/start/prerequisites/) for your system, Rust and Node.js, then run `npm ci`;
graphify is optional.

## Running

```bash
npm run tauri dev            # the app: ng serve on :4200 plus the Rust backend
docker compose up -d --wait  # local PostgreSQL (localhost:54329), MySQL (localhost:33069) and an SSH server (localhost:22229)
```

The local databases use user, password and database `oxbow`, with TLS enabled on PostgreSQL.

In development, macOS may ask for your login password the first time Oxbow reads a saved password from the
Keychain after each Rust rebuild: the dev binary is signed ad hoc, so every build looks like a new app to the
Keychain. Choose **Always Allow**. Signed release builds are not affected.

## Checks

Run the checks for the side you changed before calling a change done.

```bash
# Frontend
npx ng build
npx ng test --watch=false

# Backend (in src-tauri/)
cargo fmt --all --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features
cargo test --all-features -- --ignored   # integration tests; needs docker compose up
```

## Sending a change

Every change reaches `main` through a pull request:

1. **Fork** the repository and create a branch from `main`, named after the kind of change: `fix/grid-selection`,
   `feat/query-folders`, `docs/setup-on-linux`.
2. **Make the change** with its tests, and go through [Before you open a pull request](#before-you-open-a-pull-request).
3. **Open the pull request against `main`.** Its title follows [Commit titles](#commit-titles), and the template asks
   for the rest. Open it as a draft if you want an opinion before it is finished.
4. **The checks run** on GitHub, for the UI and for the backend. Both have to pass.
5. **Review.** Answer comments with new commits instead of rewriting the ones already reviewed.
6. **Merge.** The pull request is squashed into one commit on `main`, with the pull request's title as the commit's
   title, and goes out in the next release.

## Before you open a pull request

- **Run the checks** for the side you changed ([Checks](#checks)): `npx ng build` and
  `npx ng test --watch=false` for the UI; `cargo fmt`, `cargo clippy` and `cargo test` in `src-tauri/` for the
  backend. A driver change also runs the integration tests against Docker.
- **Follow the project's rules.** `CLAUDE.md` lists the ones every change follows, and `.claude/skills/` holds the
  conventions for Angular (`oxbow-angular`), the UI (`oxbow-design`) and Rust (`oxbow-rust`).
- **Keep a pull request to one change**, since it becomes one commit. A bug fix and a refactor are two pull requests.

## Commit titles

Commit titles follow [Conventional Commits](https://www.conventionalcommits.org):
`type(scope): imperative summary in lower case`, for example `fix(grid): keep the selection after a refresh`.
Types and scopes are listed in `CLAUDE.md`. The body says why the change is needed, in sentences.

## Branches and versions

- **`main`** holds the next release. Keep it working: anyone may build from it at any time.
- **Tags** mark the releases: `vX.Y.Z`, on the commit titled `chore(release): X.Y.Z`.
- **`X.Y.x`** (for example `0.15.x`) exists only when a released version needs a fix and `main` already has changes that
  are not ready to go out. It starts from the release's tag. The fix is merged into `main` first and then
  cherry-picked to that branch, so the next version has it too.

Versions follow [Semantic Versioning](https://semver.org). While Oxbow is in beta (`0.y.z`), new features raise the
middle number, and a release of fixes and small improvements raises the last one. The maintainer picks the version and
publishes it; a pull request does not change version numbers or release notes.

## Project layout

| Path | What is there |
|---|---|
| `src/app/core/ipc/` | Typed services for the Tauri commands several features share; with each feature's `ipc/` folder, the only place the UI talks to Rust |
| `src/app/features/` | UI by feature: connections, editor, mcp, query-tabs, results, schema, sidebar, window… |
| `src/styles/tokens.css` | Design tokens (colors, spacing, sizes) |
| `src-tauri/src/<domain>/` | Each domain with its commands, service and types: `connections`, `sessions`, `edits`, `export`, `import`, `history`, `mcp`… |
| `src-tauri/src/commands/` | What every command shares: errors and the query stream |
| `src-tauri/src/secrets/` | The Keychain behind a `SecretStore` trait |
| `src-tauri/src/drivers/` | PostgreSQL, MySQL and SQLite drivers behind one contract |
| `src-tauri/tests/` | Integration tests against the Docker databases |

## License

Oxbow is licensed under the [GNU Affero General Public License v3.0](LICENSE), with the additional terms in
[NOTICE.md](NOTICE.md).

You make your contributions under the [MIT License](https://opensource.org/license/mit), and there is nothing to sign.
You keep the copyright of what you write. Once merged, it is part of Oxbow and available to everyone under the AGPL.
MIT also lets the project offer Oxbow under other terms later, a paid edition included, without asking each
contributor.

By opening a pull request you confirm that you wrote the change, or that you say in it where it comes from and under
which license, and that you have the right to contribute it, with your employer's permission if you need it.

The license of every contribution:

> Copyright (c) the contributors to Oxbow, each for their own contributions
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
> rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
> permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
> Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
> WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
> COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
> OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
