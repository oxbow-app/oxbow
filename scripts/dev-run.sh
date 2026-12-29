#!/bin/sh
# Cargo runner (see src-tauri/.cargo/config.toml). Before the app binary runs, signs it with the
# "Oxbow Development" certificate when this machine has one, so the Keychain recognizes every rebuild
# as the same app and asks for access once instead of after each compile. Without the certificate, or
# for any other binary (tests, oxbow-mcp), it only runs the command.
set -eu

IDENTITY="Oxbow Development"

if [ "$(basename "$1")" = "Oxbow" ] &&
  security find-identity -p codesigning 2>/dev/null | grep -q "\"$IDENTITY\""; then
  codesign --force --sign "$IDENTITY" --identifier dev.oxbow.desktop "$1"
fi
exec "$@"
