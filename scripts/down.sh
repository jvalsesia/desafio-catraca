#!/usr/bin/env bash
# Stop command: removes every container and the network created by up.sh and
# gates.sh. Data volumes are kept unless --volumes is given.
# Usage: ./scripts/down.sh [--volumes]

# shellcheck source-path=SCRIPTDIR source=lib/common.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib/common.sh"

extra_args=()
for arg in "$@"; do
  case "${arg}" in
    --volumes | -v) extra_args+=(--volumes) ;;
    -h | --help)
      printf 'Usage: ./scripts/down.sh [--volumes]\n'
      exit 0
      ;;
    *) fail "Unknown option: ${arg}. Usage: ./scripts/down.sh [--volumes]" ;;
  esac
done

require_docker

log "Stopping Catraca..."
compose --profile gates down --remove-orphans ${extra_args[@]+"${extra_args[@]}"}

if [[ ${#extra_args[@]} -gt 0 ]]; then
  log "Catraca is stopped. Containers, network and data volumes were removed."
else
  log "Catraca is stopped. Containers and network were removed; the database volume was kept (use --volumes to wipe it)."
fi
