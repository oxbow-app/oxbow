#!/usr/bin/env bash
# Runs a command in the Linux build container, from the project root:
#   scripts/linux/run.sh npm ci
#   scripts/linux/run.sh npm run tauri build -- --bundles appimage
# node_modules and the build outputs live in volumes, apart from the host's. OXBOW_LINUX_PLATFORM picks the
# architecture (linux/arm64 or linux/amd64; by default the host's). The compose databases are on host.docker.internal.
set -euo pipefail
cd "$(dirname "$0")/../.."

platform="${OXBOW_LINUX_PLATFORM:-}"
name="oxbow-linux${platform:+-${platform#linux/}}"

docker build --progress=plain ${platform:+--platform "$platform"} -t "$name" scripts/linux >&2
exec docker run --rm ${platform:+--platform "$platform"} \
  --add-host host.docker.internal:host-gateway \
  -v "$PWD:/src" -w /src \
  -v "$name-node-modules:/src/node_modules" \
  -v "$name-target:/src/src-tauri/target" \
  -v "$name-dist:/src/dist" \
  -v "$name-angular:/src/.angular" \
  -v "$name-cargo:/opt/cargo/registry" \
  -e CARGO_PROFILE_DEV_DEBUG=0 \
  -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}" \
  "$name" "$@"
