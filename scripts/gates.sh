#!/usr/bin/env bash
# Gates command: runs every quality gate inside the `gates` container against
# the current working tree, with a throwaway test database, and exits non-zero
# naming the failed stages. Leaves no gates or test-db container behind.
# Usage: ./scripts/gates.sh

# shellcheck source-path=SCRIPTDIR source=lib/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"

if [[ $# -gt 0 ]]; then
  fail "gates.sh takes no arguments (got: $*)."
fi

require_docker

cleanup() {
  compose --profile gates rm --stop --force test-db >/dev/null 2>&1 || true
  # When the app stack is not running, also drop the network `run` created.
  if [[ -z "$(compose --profile gates ps --all -q 2>/dev/null || true)" ]]; then
    compose --profile gates down --remove-orphans >/dev/null 2>&1 || true
  fi
}
trap 'cleanup; exit 130' INT TERM

log "Running the gates in a container (the first run builds the toolchain image and downloads dependencies)..."
status=0
compose --profile gates run --rm --build gates || status=$?
cleanup

if [[ ${status} -eq 0 ]]; then
  log "Gates passed."
else
  printf 'ERROR: Gates failed (exit %s). See the summary above for the failed stages.\n' "${status}" >&2
fi
exit "${status}"
