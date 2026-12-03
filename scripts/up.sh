#!/usr/bin/env bash
# Start command: builds and starts db, api and web, waits until all of them are
# healthy (migrations applied, seed loaded) and prints the addresses.
# Usage: ./scripts/up.sh            (port: CATRACA_PORT, default 3000)

# shellcheck source-path=SCRIPTDIR source=lib/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"

readonly PORT="${CATRACA_PORT:-3000}"
readonly WAIT_TIMEOUT=300

if [[ $# -gt 0 ]]; then
  fail "up.sh takes no arguments (got: $*). Set CATRACA_PORT to change the port."
fi

require_docker

# The host port must be free, unless it is our own running web container.
web_running="$(compose ps --status running -q web 2>/dev/null || true)"
if [[ -z "${web_running}" ]] && port_in_use "${PORT}"; then
  owner="$(port_owner_hint "${PORT}")"
  fail "Port ${PORT} is already in use${owner:+ by ${owner}}. Stop that process or choose another port with CATRACA_PORT=<port> ./scripts/up.sh."
fi

log "Building images and starting Catraca (the first run on a cold Docker cache can take several minutes)..."
if ! compose up -d --build --wait --wait-timeout "${WAIT_TIMEOUT}"; then
  printf '\n' >&2
  warn "Catraca did not become healthy. Last 50 log lines of each service:"
  for service in db api web; do
    printf '\n----- %s -----\n' "${service}" >&2
    compose logs --no-color --tail 50 "${service}" >&2 2>&1 || true
  done
  printf '\n' >&2
  log "Removing the half-started containers..."
  compose down --remove-orphans >&2 2>&1 || true
  fail "Catraca failed to start. See the logs above for the cause."
fi

cat <<BANNER

Catraca is up
  WEB = http://localhost:${PORT}   (storefront and organizer area)
  API = http://localhost:${PORT}   (partner API under /api/partner, health at /health)

Credentials and the partner key: README.md, section "Credenciais".
Stop with ./scripts/down.sh
BANNER
