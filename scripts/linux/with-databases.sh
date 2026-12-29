#!/usr/bin/env bash
# Runs a command in the Linux build container with the host's compose databases on the localhost ports the
# integration tests expect. On the host: docker compose up -d --wait, then
#   scripts/linux/run.sh scripts/linux/with-databases.sh sh -c 'cd src-tauri && cargo test --all-features -- --ignored'
set -euo pipefail

for port in 54329 33069 22229; do
  socat "TCP-LISTEN:$port,fork,reuseaddr" "TCP:host.docker.internal:$port" &
done
exec "$@"
