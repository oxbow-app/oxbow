#!/usr/bin/env bash
# Builds a release of Oxbow for macOS (Apple silicon) and leaves everything to publish in dist/release/vX.Y.Z/:
# the .dmg for new installs, the signed .app.tar.gz the updater installs, and latest.json, which points the
# installed apps at it. It does not publish, commit or tag: it prints those commands at the end.
#
#   scripts/release.sh 0.2.0 [notes.md] [--windows] [--linux]
#
# With --windows it also builds the Windows x64 installer on a Windows machine reached over SSH
# ($OXBOW_WINDOWS_HOST, by default `oxbow-win`; it needs Git, Node, Rust with the x86_64-pc-windows-msvc target
# and the MSVC build tools). The working tree is copied there, built in C:\src\oxbow-release, and the installer
# comes back to be signed here for the updater, so the updater's key never leaves this Mac. On Windows the
# installer is also what the updater downloads, and latest.json lists both platforms.
#
# With --linux it also builds the x64 AppImage in Docker (scripts/linux/run.sh; slow, since it runs emulated on
# this Mac). It comes back to be signed here too, and the updater downloads the AppImage itself.
#
# The notes file (Markdown) is the GitHub release's text; its summary, between the "# " title and the first
# "## " heading, also goes into latest.json, which the app shows in its update notice. The updater's private key is read from $OXBOW_UPDATER_KEY (default ~/.tauri/oxbow-updater.key);
# its password from $TAURI_SIGNING_PRIVATE_KEY_PASSWORD, or asked for.
#
# The app is signed with the self-signed "Oxbow Release" certificate in the login keychain ($OXBOW_SIGNING_IDENTITY
# to use another), not ad hoc: the Keychain then keeps a user's "Always Allow" from one version to the next, since
# the app's identity is the certificate rather than the hash of each build. Gatekeeper still asks on first open.
set -euo pipefail

RELEASES_REPO="oxbow-app/oxbow"
DMG_NAME="Oxbow-macOS-arm64.dmg"
UPDATE_NAME="Oxbow-macOS-arm64.app.tar.gz"
WINDOWS_SETUP_NAME="Oxbow-Windows-x64-setup.exe"
WINDOWS_TARGET="x86_64-pc-windows-msvc"
LINUX_APPIMAGE_NAME="Oxbow-Linux-x86_64.AppImage"
windows_host="${OXBOW_WINDOWS_HOST:-oxbow-win}"

with_windows=false
with_linux=false
positional=()
for argument in "$@"; do
  case "$argument" in
    --windows) with_windows=true ;;
    --linux) with_linux=true ;;
    *) positional+=("$argument") ;;
  esac
done
version="${positional[0]:-}"
notes_file="${positional[1]:-}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "usage: scripts/release.sh X.Y.Z [notes.md] [--windows] [--linux]" >&2
  exit 1
fi
if [[ -n "$notes_file" && ! -f "$notes_file" ]]; then
  echo "the notes file $notes_file does not exist" >&2
  exit 1
fi
if [[ -n "$notes_file" ]]; then
  # Checked before the build, which takes minutes: the release page needs the install steps, and the
  # SHA-256 line is written after them once the installers exist.
  if ! grep -q '^## Install or Update$' "$notes_file"; then
    echo "the notes file $notes_file has no \"## Install or Update\" section; copy it from the latest notes" >&2
    exit 1
  fi
  # Absolute, since the script moves to the repository root before reading or writing it.
  notes_file="$(cd "$(dirname "$notes_file")" && pwd)/$(basename "$notes_file")"
fi
if [[ "$(uname -s)-$(uname -m)" != "Darwin-arm64" ]]; then
  echo "this script builds the Apple silicon release; run it on a Mac with Apple silicon" >&2
  exit 1
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "the working tree has changes; commit or stash them first, so the release matches a commit" >&2
  exit 1
fi
if $with_windows && ! ssh -o ConnectTimeout=10 "$windows_host" "exit 0"; then
  echo "cannot reach the Windows build machine over SSH ($windows_host); start it, or set OXBOW_WINDOWS_HOST" >&2
  exit 1
fi
if $with_linux && ! docker info >/dev/null 2>&1; then
  echo "Docker is not running; the Linux build needs it" >&2
  exit 1
fi

key_file="${OXBOW_UPDATER_KEY:-$HOME/.tauri/oxbow-updater.key}"
if [[ ! -f "$key_file" ]]; then
  echo "no updater key at $key_file; set OXBOW_UPDATER_KEY to where it is" >&2
  exit 1
fi
export TAURI_SIGNING_PRIVATE_KEY
TAURI_SIGNING_PRIVATE_KEY="$(cat "$key_file")"
if [[ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]]; then
  read -r -s -p "Password of the updater key: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  echo
fi
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD

# Tauri signs the bundle with this identity instead of the ad hoc one in tauri.conf.json.
export APPLE_SIGNING_IDENTITY="${OXBOW_SIGNING_IDENTITY:-Oxbow Release}"
if ! security find-identity -p codesigning | grep -q "\"$APPLE_SIGNING_IDENTITY\""; then
  echo "no code signing identity \"$APPLE_SIGNING_IDENTITY\" in the keychain; create a Code Signing certificate with that name in Keychain Access, or set OXBOW_SIGNING_IDENTITY" >&2
  exit 1
fi

echo "== Version $version"
# Only the version lines change, so the files keep their layout.
sed -i '' -E "1,/\"version\": /s/\"version\": \"[^\"]*\"/\"version\": \"$version\"/" src-tauri/tauri.conf.json
sed -i '' -E "1,/^version = /s/^version = \".*\"/version = \"$version\"/" src-tauri/Cargo.toml
# Cargo.lock follows the new version.
cargo metadata --manifest-path src-tauri/Cargo.toml --format-version 1 >/dev/null

# Rust and C keep the source paths of what they compile in the binary, for panic messages and assertions. Short
# names replace this machine's folders. Cargo splits these flags on \x1f, not on spaces.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo"$'\x1f'"--remap-path-prefix=$root=/oxbow"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$cargo_home=/cargo -ffile-prefix-map=$root=/oxbow"

echo "== Build"
npm run tauri build -- --bundles app,dmg

bundle="src-tauri/target/release/bundle"
# A build signed ad hoc would make every user's Keychain ask again; stop before anything is published.
if ! codesign -d -r- "$bundle/macos/Oxbow.app" 2>&1 | grep -q "certificate leaf"; then
  echo "Oxbow.app is not signed with \"$APPLE_SIGNING_IDENTITY\"" >&2
  exit 1
fi
for binary in "$bundle/macos/Oxbow.app/Contents/MacOS/"*; do
  if grep -qaF "$HOME/" "$binary"; then
    echo "$binary contains paths of this machine ($HOME)" >&2
    exit 1
  fi
done
out="dist/release/v$version"
rm -rf "$out"
mkdir -p "$out"
cp "$bundle/dmg/Oxbow_${version}_aarch64.dmg" "$out/$DMG_NAME"
cp "$bundle/macos/Oxbow.app.tar.gz" "$out/$UPDATE_NAME"
signature="$(cat "$bundle/macos/Oxbow.app.tar.gz.sig")"
windows_signature=""

if $with_windows; then
  echo "== Windows build on $windows_host"
  # The working tree, version change included; node_modules and Cargo's target stay on the build machine
  # between releases, and everything else there is replaced.
  # COPYFILE_DISABLE keeps macOS's tar from adding a "._" file of extended attributes next to each file, which
  # the build there would read as source (a "._default.json" capability is not valid JSON).
  git ls-files -z | COPYFILE_DISABLE=1 tar --null -T - -cf "$out/source.tar"
  ssh "$windows_host" 'New-Item -ItemType Directory -Force C:\src\oxbow-release\src-tauri | Out-Null;
    Get-ChildItem -Force C:\src\oxbow-release | Where-Object Name -NotIn node_modules, src-tauri | Remove-Item -Recurse -Force;
    Get-ChildItem -Force C:\src\oxbow-release\src-tauri | Where-Object Name -NE target | Remove-Item -Recurse -Force'
  scp -q "$out/source.tar" "$windows_host:C:/src/oxbow-release/source.tar"
  rm "$out/source.tar"
  # The updater signature is made here instead, so the build there skips it; without a key, a build that
  # creates updater artifacts fails.
  ssh "$windows_host" "cd C:\src\oxbow-release; tar -xf source.tar; Remove-Item source.tar;
    Set-Content -Encoding ascii no-updater-artifacts.json '{\"bundle\":{\"createUpdaterArtifacts\":false}}';
    npm.cmd ci; if (\$LASTEXITCODE) { exit \$LASTEXITCODE };
    \$env:CARGO_ENCODED_RUSTFLAGS = '--remap-path-prefix=' + \$env:USERPROFILE + '\.cargo=/cargo';
    npm.cmd run tauri build -- --target $WINDOWS_TARGET --bundles nsis --config no-updater-artifacts.json;
    if (\$LASTEXITCODE) { exit \$LASTEXITCODE };
    if (Select-String -Quiet -SimpleMatch \$env:USERPROFILE src-tauri/target/$WINDOWS_TARGET/release/*.exe) {
      [Console]::Error.WriteLine('the Windows build contains paths of the machine it ran on'); exit 1 }"
  scp -q "$windows_host:C:/src/oxbow-release/src-tauri/target/$WINDOWS_TARGET/release/bundle/nsis/Oxbow_${version}_x64-setup.exe" \
    "$out/$WINDOWS_SETUP_NAME"
  npx tauri signer sign --app-version "$version" "$out/$WINDOWS_SETUP_NAME" >/dev/null
  windows_signature="$(cat "$out/$WINDOWS_SETUP_NAME.sig")"
  rm "$out/$WINDOWS_SETUP_NAME.sig"
fi

linux_signature=""
if $with_linux; then
  echo "== Linux build in Docker"
  # The container's dist/ is a volume of its own; the root tmp/ is shared with this Mac and not versioned.
  OXBOW_LINUX_PLATFORM=linux/amd64 scripts/linux/run.sh sh -c "npm ci && \
    npm run tauri build -- --bundles appimage --config '{\"bundle\":{\"createUpdaterArtifacts\":false}}' && \
    mkdir -p tmp/linux && cp src-tauri/target/release/bundle/appimage/Oxbow_${version}_amd64.AppImage tmp/linux/$LINUX_APPIMAGE_NAME"
  mv "tmp/linux/$LINUX_APPIMAGE_NAME" "$out/$LINUX_APPIMAGE_NAME"
  npx tauri signer sign --app-version "$version" "$out/$LINUX_APPIMAGE_NAME" >/dev/null
  linux_signature="$(cat "$out/$LINUX_APPIMAGE_NAME.sig")"
  rm "$out/$LINUX_APPIMAGE_NAME.sig"
fi

node -e '
  const fs = require("fs");
  const [version, notesFile, out, signature, url, windowsSignature, windowsUrl, linuxSignature, linuxUrl] = process.argv.slice(1);
  const platforms = { "darwin-aarch64": { signature, url } };
  if (windowsSignature) {
    platforms["windows-x86_64"] = { signature: windowsSignature, url: windowsUrl };
  }
  if (linuxSignature) {
    platforms["linux-x86_64"] = { signature: linuxSignature, url: linuxUrl };
  }
  const manifest = {
    version,
    // Only the summary before the first "## " heading: the update notice is small, and the install
    // steps and the SHA-256 are for the release page, not for someone already running Oxbow.
    notes: notesFile ? fs.readFileSync(notesFile, "utf8").split(/^## /m)[0].replace(/^# .*$/m, "").trim() : "",
    pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms,
  };
  fs.writeFileSync(`${out}/latest.json`, JSON.stringify(manifest, null, 2) + "\n");
' "$version" "$notes_file" "$out" \
  "$signature" "https://github.com/$RELEASES_REPO/releases/download/v$version/$UPDATE_NAME" \
  "$windows_signature" "https://github.com/$RELEASES_REPO/releases/download/v$version/$WINDOWS_SETUP_NAME" \
  "$linux_signature" "https://github.com/$RELEASES_REPO/releases/download/v$version/$LINUX_APPIMAGE_NAME"

sha="$(shasum -a 256 "$out/$DMG_NAME" | cut -d' ' -f1)"
assets="$out/$DMG_NAME $out/$UPDATE_NAME $out/latest.json"
hashes="SHA-256 of $DMG_NAME:
$sha"
sha_line="**SHA-256:** \`$sha\` (macOS)"
if $with_windows; then
  windows_sha="$(shasum -a 256 "$out/$WINDOWS_SETUP_NAME" | cut -d' ' -f1)"
  assets="$assets $out/$WINDOWS_SETUP_NAME"
  hashes="$hashes

SHA-256 of $WINDOWS_SETUP_NAME:
$windows_sha"
  sha_line="$sha_line, \`$windows_sha\` (Windows)"
fi
if $with_linux; then
  linux_sha="$(shasum -a 256 "$out/$LINUX_APPIMAGE_NAME" | cut -d' ' -f1)"
  assets="$assets $out/$LINUX_APPIMAGE_NAME"
  hashes="$hashes

SHA-256 of $LINUX_APPIMAGE_NAME:
$linux_sha"
  sha_line="$sha_line, \`$linux_sha\` (Linux)"
fi
notes_arg='--notes-file <notes.md>'
notes_step="1. Add the SHA-256 to the release notes:
   $sha_line"
if [[ -n "$notes_file" ]]; then
  notes_arg="--notes-file $notes_file"
  # Replaces the line a previous run wrote, so building again does not repeat it.
  node -e '
    const fs = require("fs");
    const [notesFile, line] = process.argv.slice(1);
    const rest = fs.readFileSync(notesFile, "utf8").replace(/^\*\*SHA-256:\*\*.*$/m, "").trimEnd();
    fs.writeFileSync(notesFile, `${rest}\n\n${line}\n`);
  ' "$notes_file" "$sha_line"
  notes_step="1. Check the SHA-256 line written at the end of $notes_file."
fi

cat <<EOF

== Ready in $out
$(ls -1 "$out")

$hashes

Next:
$notes_step
2. Commit the version, tag it and push both, so the release is published on this commit:
   git commit -am "chore(release): $version"
   git tag v$version && git push origin HEAD v$version
3. Publish. Not as a pre-release: releases/latest/download ignores those, and both the website button and
   the updater would miss it.
   gh release create v$version $assets \\
     --repo $RELEASES_REPO --verify-tag --title "Oxbow $version (beta)" $notes_arg
EOF
