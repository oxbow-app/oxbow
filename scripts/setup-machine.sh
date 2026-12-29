#!/bin/sh
# Prepares a machine to work on Oxbow: everything that cannot live in the repo.
# Safe to run again: each step skips what is already done.
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)

step() { printf '\n==> %s\n' "$1"; }
missing=0
need() { printf 'MISSING: %s\n' "$1" >&2; missing=1; }

step "requirements (see CONTRIBUTING.md)"
xcode-select -p >/dev/null 2>&1 || need "Xcode Command Line Tools: xcode-select --install"
command -v brew >/dev/null 2>&1 || need "Homebrew: https://brew.sh"
if command -v rustc >/dev/null 2>&1; then
  rust=$(rustc --version | cut -d' ' -f2)
  [ "$(printf '1.90\n%s\n' "$rust" | sort -V | head -1)" = "1.90" ] || need "Rust 1.90 or newer (found $rust): rustup update"
else
  need "Rust 1.90 or newer: https://rustup.rs"
fi
if command -v node >/dev/null 2>&1; then
  node -e "const [a,b]=process.versions.node.split('.').map(Number);process.exit((a===22&&b>=22)||(a===24&&b>=15)||a>=26?0:1)" ||
    echo "WARNING: Node $(node --version) is outside Angular 22's range (22.22+, 24.15+, 26+); use 24 LTS" >&2
else
  need "Node.js 24 LTS: https://nodejs.org"
fi
command -v docker >/dev/null 2>&1 || echo "note: Docker not found; only needed for the integration tests"
[ "$missing" = 0 ] || { echo "Install the missing tools and run this script again." >&2; exit 1; }

step "uv (installs graphify with its own Python; macOS ships 3.9, graphify needs 3.10+)"
if ! command -v uv >/dev/null 2>&1; then
  brew install uv
fi

step "graphify (the code graph agents query before reading files)"
if ! uv tool list 2>/dev/null | grep -q '^graphifyy '; then
  uv tool install graphifyy
fi
# Puts ~/.local/bin on the PATH in ~/.zshenv, which the project's hooks need to find `graphify`.
uv tool update-shell >/dev/null 2>&1 || true
GRAPHIFY="$HOME/.local/bin/graphify"

step "graphify git hooks (rebuild the graph after commit, checkout and merge; .git/hooks is not versioned)"
cd "$ROOT"
"$GRAPHIFY" hook install

step "first graph build (code only, offline)"
GRAPHIFY_BACKEND=none "$GRAPHIFY" update .

step "npm dependencies"
npm install

step "dev signing certificate (so the Keychain asks once, not after every rebuild)"
if security find-identity -p codesigning 2>/dev/null | grep -q '"Oxbow Development"'; then
  echo "found \"Oxbow Development\""
else
  echo "not found: create it in Keychain Access > Certificate Assistant > Create a Certificate,"
  echo "named \"Oxbow Development\", Self Signed Root, type Code Signing (see scripts/dev-run.sh)"
fi

printf '\nDone. Open a new terminal, so the PATH change applies.\n'
