#!/usr/bin/env bash
# Shared helpers for the Catraca harness scripts. Source it; do not run it.
# shellcheck shell=bash

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
readonly REPO_ROOT
readonly DOCKER_DOWN_MESSAGE="Docker is not running. Start Docker and run the command again."

log() {
  printf '==> %s\n' "$*"
}

warn() {
  printf 'WARNING: %s\n' "$*" >&2
}

fail() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

# The Docker CLI must exist, its daemon must answer and Compose v2 must be there.
require_docker() {
  if ! command -v docker >/dev/null 2>&1; then
    fail "${DOCKER_DOWN_MESSAGE} (the docker command was not found: install Docker with the Compose v2 plugin)"
  fi
  if ! docker info >/dev/null 2>&1; then
    fail "${DOCKER_DOWN_MESSAGE}"
  fi
  if ! docker compose version >/dev/null 2>&1; then
    fail "Docker Compose v2 is not available (\`docker compose\`). Install the Compose plugin and run the command again."
  fi
}

# `docker compose` pinned to this repository, whatever the caller's directory.
compose() {
  docker compose --project-directory "${REPO_ROOT}" -f "${REPO_ROOT}/compose.yaml" "$@"
}

# True when something accepts TCP connections on the given host port.
port_in_use() {
  local port="$1"
  if (exec 3<>"/dev/tcp/127.0.0.1/${port}") 2>/dev/null; then
    return 0
  fi
  if command -v lsof >/dev/null 2>&1 && lsof -nP -iTCP:"${port}" -sTCP:LISTEN >/dev/null 2>&1; then
    return 0
  fi
  return 1
}

# Best-effort description of the process that holds a port (may be empty).
port_owner_hint() {
  local port="$1"
  if command -v lsof >/dev/null 2>&1; then
    lsof -nP -iTCP:"${port}" -sTCP:LISTEN 2>/dev/null | awk 'NR == 2 { print $1 " (pid " $2 ")" }'
  elif command -v ss >/dev/null 2>&1; then
    ss -ltnpH "sport = :${port}" 2>/dev/null | sed -n 's/.*users:((\("[^"]*"\),pid=\([0-9]*\).*/\1 (pid \2)/p' | head -n 1
  fi
}
