#!/usr/bin/env bash
# Runs inside the `gates` container (see compose.yaml, profile `gates`), with
# the working tree mounted at /workspace. Runs ALL stages, prints a summary and
# exits 1 if any stage failed, naming the failed stages.

set -uo pipefail

WORKSPACE="${WORKSPACE:-/workspace}"
FRONTEND_BUILD_DIR="${FRONTEND_BUILD_DIR:-/build/frontend}"
cd "${WORKSPACE}" || exit 2

STAGES=(shellcheck rustfmt clippy architecture backend-tests frontend-lint frontend-typecheck frontend-tests)
declare -A RESULT=()
FAILED=()

record() {
  local stage="$1" status="$2"
  if [[ "${status}" -eq 0 ]]; then
    RESULT[${stage}]="PASS"
  else
    RESULT[${stage}]="FAIL"
    FAILED+=("${stage}")
  fi
}

run_stage() {
  local stage="$1"
  shift
  printf '\n==> [%s] %s\n' "${stage}" "$*"
  "$@"
  local status=$?
  record "${stage}" "${status}"
  printf '==> [%s] %s\n' "${stage}" "${RESULT[${stage}]}"
}

skip_stage() {
  local stage="$1" reason="$2"
  printf '\n==> [%s] FAIL (%s)\n' "${stage}" "${reason}"
  record "${stage}" 1
}

# ── Shell ────────────────────────────────────────────────────────────────────
run_stage shellcheck shellcheck -x scripts/*.sh scripts/lib/*.sh

# ── Backend ──────────────────────────────────────────────────────────────────
# Cargo decides freshness by file mtime, and CARGO_TARGET_DIR is a volume
# shared by every checkout (branches, worktrees). Build from a copy whose files
# all carry the current time, so a stale artifact can never pass for fresh.
BACKEND_BUILD_DIR="${BACKEND_BUILD_DIR:-/build/backend}"
prepare_backend() {
  rm -rf "${BACKEND_BUILD_DIR}" && mkdir -p "${BACKEND_BUILD_DIR}" || return 1
  tar -C "${WORKSPACE}/backend" --exclude=./target -cf - . |
    tar -C "${BACKEND_BUILD_DIR}" -m -xf -
}

run_stage rustfmt cargo fmt --manifest-path backend/Cargo.toml --all -- --check
run_stage architecture node tools/check-architecture-rust.mjs --cwd=backend
printf '\n==> [backend-setup] copying backend/ to %s\n' "${BACKEND_BUILD_DIR}"
if prepare_backend; then
  run_stage clippy cargo clippy --manifest-path "${BACKEND_BUILD_DIR}/Cargo.toml" --workspace --all-targets --locked -- -D warnings
  run_stage backend-tests cargo test --manifest-path "${BACKEND_BUILD_DIR}/Cargo.toml" --workspace --locked
else
  skip_stage clippy "backend sources could not be copied"
  skip_stage backend-tests "backend sources could not be copied"
fi

# ── Frontend ─────────────────────────────────────────────────────────────────
# Work on a container-local copy so the host tree never gets root-owned
# node_modules or build output; node_modules lives in a named volume.
prepare_frontend() {
  mkdir -p "${FRONTEND_BUILD_DIR}/node_modules" || return 1
  find "${FRONTEND_BUILD_DIR}" -mindepth 1 -maxdepth 1 ! -name node_modules -exec rm -rf {} + || return 1
  tar -C "${WORKSPACE}/frontend" --exclude=./node_modules --exclude=./dist -cf - . |
    tar -C "${FRONTEND_BUILD_DIR}" -m -xf - || return 1
  # Incremental TypeScript state must not outlive the checkout it came from.
  rm -rf "${FRONTEND_BUILD_DIR}/node_modules/.tmp" "${FRONTEND_BUILD_DIR}/node_modules/.vite"
  local lock_hash stamp="${FRONTEND_BUILD_DIR}/node_modules/.catraca-lock-hash"
  lock_hash="$(sha256sum "${FRONTEND_BUILD_DIR}/package-lock.json" | cut -d' ' -f1)"
  if [[ ! -f "${stamp}" || "$(cat "${stamp}")" != "${lock_hash}" ]]; then
    (cd "${FRONTEND_BUILD_DIR}" && npm ci --no-audit --no-fund) || return 1
    printf '%s' "${lock_hash}" >"${stamp}"
  fi
}

printf '\n==> [frontend-setup] copying frontend/ and installing dependencies\n'
if prepare_frontend; then
  cd "${FRONTEND_BUILD_DIR}" || exit 2
  run_stage frontend-lint npm run --silent lint
  run_stage frontend-typecheck npm run --silent typecheck
  run_stage frontend-tests npm test
  cd "${WORKSPACE}" || exit 2
else
  for stage in frontend-lint frontend-typecheck frontend-tests; do
    skip_stage "${stage}" "frontend dependencies could not be installed"
  done
fi

# ── Summary ──────────────────────────────────────────────────────────────────
printf '\n==> Gates summary\n'
for stage in "${STAGES[@]}"; do
  printf '  %-20s %s\n' "${stage}" "${RESULT[${stage}]:-FAIL}"
done

if [[ ${#FAILED[@]} -eq 0 ]]; then
  printf '\nAll %s stages passed.\n' "${#STAGES[@]}"
  exit 0
fi
printf '\n%s of %s stages failed. Failed stages: %s\n' "${#FAILED[@]}" "${#STAGES[@]}" "${FAILED[*]}"
exit 1
