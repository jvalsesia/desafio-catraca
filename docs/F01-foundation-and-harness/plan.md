# Implementation Plan: Foundation and Harness

**Prerequisites:**
- Docker Engine with Compose v2, Git, Bash (Linux or macOS; WSL on Windows)
- Internet access to Docker Hub on the first build (`postgres:16-alpine`, `nginx:1.27-alpine`, `node:22-bookworm-slim`, `rust:<pinned>-bookworm`, `debian:bookworm-slim`)
- Reference material: the `ironclad:clean-arch` skill (`SKILL.md`, `references/architecture/`, `templates/initial-project-rust/`, `scripts/check-architecture-rust.mjs`)
- No environment variables or `.env` file are required; every runtime setting has a default in `compose.yaml` (see spec §3 and §4)

### Stage 1: Repository Skeleton

**1. Repository hygiene** - Initialize the repository layout at the root (`backend/`, `frontend/`, `docker/`, `scripts/`, `tools/`, `docs/`) together with ignore files and editor settings so build outputs, dependencies, local tool caches and env files never get committed or sent to Docker build contexts.

**2. Rust workspace bootstrap** - Create the Cargo workspace in `backend/` following the clean-arch workspace layout (four crates, shared dependency versions, shared lints, clippy config, pinned toolchain), without the template's example `user` feature. Vendor the architecture check script into `tools/` unchanged.

**3. Frontend bootstrap** - Scaffold the Vite + React + TypeScript app in `frontend/` with strict type checking, linting, Vitest with Testing Library, and a dev-server proxy to the local stack, exposing the `build`, `lint`, `typecheck` and `test` scripts the gates will call.

### Stage 2: Backend Foundation

**4. Configuration and composition root** - Implement the single configuration module (environment and subcommand parsing) and the composition root that wires the pool, migrations, seed runner and router, with `serve` and `seed` subcommands and graceful shutdown on termination signals, as described in spec §3 D11 and §4.

**5. Schema and seed pipeline** - Add the foundation migration and the SQL seed runner with its run-history bookkeeping, plus the bootstrap seed file, so every start (and every explicit seed run) applies all seed files idempotently in order and fails loudly naming the offending file.

**6. Health check and HTTP plumbing** - Build the `system` feature across domain, use case, queries and HTTP layers, the central HTTP error mapper and JSON extractor, and the JSON 404 fallback for unknown API routes, following the error envelope in spec §5.

### Stage 3: Frontend Shell

**7. Layout and routing** - Create the application layout with the "Catraca" header and an auth slot, the route table with the storefront placeholder at `/` and the not-found page, so later features only register routes and pages.

**8. Shared client and formatters** - Provide the shared API client that surfaces backend error codes, and the pt-BR money and date-time formatters (plus the price-input parser) that later features reuse instead of writing their own.

### Stage 4: Containers and Harness

**9. Images and reverse proxy** - Write the API, web and gates Dockerfiles and the nginx configuration that serves the SPA with history fallback and proxies the API and health routes to the backend, per the topology in spec §2.

**10. Compose environment** - Define the Compose project with the database, API and web services, their healthchecks and startup ordering, named volumes, inline defaults (no secrets), and the `gates` profile with the throwaway test database and the gates runner.

**11. Start and stop commands** - Implement the shared shell helpers and the start and stop scripts with their preflight checks, wait-for-healthy behavior, failure cleanup, user-facing messages and optional volume wipe, as specified in spec §3 D9–D10.

**12. Gates command** - Implement the host-side gates launcher and the in-container stage runner covering shell linting, Rust formatting, clippy, architecture check, backend tests, frontend lint, type check and frontend tests, with a summary that names every failed stage and no containers left behind.

### Stage 5: Harness Documents

**13. Agent entry point** - Write `AGENTS.md` with the commands, stack and layout, condensed architecture rules and gate list, the R01–R13 rules summary and ticket status vocabulary, the project conventions (migration and seed numbering, error envelope, shared frontend modules, branch and evaluation rules) and the artifact map; add `CLAUDE.md` pointing to it.

**14. README** - Write the Portuguese `README.md` with every section the challenge requires, filling what F01 knows (prerequisites, commands, addresses, stack rationale, artifact map) and clearly marking the parts later features complete (credentials, partner key, concurrency and gateway decisions, parallel-wave PR links).
