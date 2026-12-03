# Spec: Foundation and Harness

## 1. Technical Overview

**What.** Bootstrap the Catraca monorepo with three parts:
- a Rust backend (Cargo workspace laid out per the `ironclad:clean-arch` architecture: `domain` ← `usecase` ← `infra` ← `app`, built on axum, tokio, sqlx and PostgreSQL 16);
- a React frontend (Vite, TypeScript, React Router), built into static files and served by nginx, which also reverse-proxies `/api/*` and `/health` to the backend;
- a Docker Compose environment driven by three shell scripts: `./scripts/up.sh`, `./scripts/down.sh` and `./scripts/gates.sh`.

The backend applies embedded migrations and then runs an idempotent SQL seed pipeline (`backend/seeds/*.sql`) on every start, before it accepts traffic. F01 ships only cross-cutting pieces:
- the health endpoint;
- a JSON 404 envelope for unknown API routes;
- the seed pipeline with one bootstrap seed;
- the frontend shell (layout, routing, placeholder storefront, not-found page, API client, pt-BR formatters);
- the harness documents (`AGENTS.md`, `CLAUDE.md`, `README.md`).

**Why.** Every later feature, every implementer working in parallel worktrees, the evaluator and the grader need an environment that:
- starts from a clean clone with one command;
- stops completely with another;
- verifies itself with a third.

The layout, naming conventions, migration and seed numbering schemes, and shared frontend helpers are fixed here, so that the four Wave-5 features working in parallel do not collide on scaffolding files.

**Scope.**

**Included:**
- Repository skeleton: `.gitignore`, `.dockerignore`, `.editorconfig`, the folder layout described in Section 4.
- Rust workspace (`backend/`): crates `domain`, `usecase`, `infra`, `app`; workspace lints; `clippy.toml`; `rust-toolchain.toml`; the vendored architecture check in `tools/`.
- Backend runtime:
  - `config.rs`, the only reader of the environment;
  - the composition root with `serve` and `seed` subcommands;
  - graceful shutdown on SIGTERM;
  - embedded migrations;
  - the SQL seed runner with a `seed_history` record;
  - the `system` feature (health check) across all layers;
  - the JSON 404 fallback for `/api/*`.
- Frontend shell (`frontend/`):
  - app layout with the "Catraca" header;
  - router with the storefront placeholder at `/` and the not-found page;
  - shared API client (`ApiError` with HTTP status and error code);
  - shared formatters for BRL money and pt-BR date-time in `America/Sao_Paulo`;
  - Vitest and Testing Library setup, ESLint, TypeScript strict mode.
- Containers:
  - `docker/api.Dockerfile` (Rust builder → debian-slim runtime);
  - `docker/web.Dockerfile` (Node build → nginx);
  - `docker/nginx.conf`;
  - `docker/gates.Dockerfile` (Rust + Node + shellcheck);
  - `compose.yaml` with services `db`, `api` and `web`, plus the `gates` profile with `test-db` and `gates`.
- Harness scripts: `scripts/up.sh`, `scripts/down.sh`, `scripts/gates.sh`, `scripts/gates-inner.sh` (runs inside the gates container) and `scripts/lib/common.sh`.
- Documents:
  - `AGENTS.md` (entry point for agents);
  - `CLAUDE.md` (pointer to `AGENTS.md`);
  - `README.md` in pt-BR, with every section the challenge requires. Sections whose content comes from later features are marked as pending.

**Input contracts (Consumes):** none. F01 is the root of the dependency graph.

**Output contracts (Provides):**
- **Seed pipeline (used by F02 and later features).** Any `backend/seeds/<NNN>_<feature>_<desc>.sql` file runs in lexical order on every backend start and on `catraca-api seed`. Each file runs in its own transaction, must be idempotent (upserts or `ON CONFLICT`), and is recorded in `seed_history`.
- **Shared conventions** consumed implicitly by every feature: migration naming, seed numbering ranges, API error envelope, frontend API client and formatters, the place where routes are registered, and the place where pages are registered.

**Deferred / not in F01:** accounts and sessions (F02); every domain table (F03+); `PARTNER_API_KEY` and gateway settings (F06 and F04 add them to `config.rs` and `compose.yaml`). Credentials and the partner key in `README.md` are filled in by F02 and F06.

**PRD traceability.**

| PRD block (F01) | Spec destination |
|---|---|
| Provides (seed pipeline) | §1 Output contracts, §4 seed runner, §6 `seed_history` |
| Capabilities (commands, health, seed idempotency, migrations, no secrets, artifacts, timezone) | §2, §3, §4, §5, §6 |
| Experience (terminal output of up/down/gates, error messages) | §3 decisions D7–D9, §4 scripts |
| Error Handling (Docker down, busy port, health timeout, seed failure, gate failure) | §4 scripts, §5 health 503, §7 tests |

## 2. Architecture Impact

**Runtime topology (`docker compose`, project name `catraca`):**

| Service | Image | Published port | Role |
|---|---|---|---|
| `db` | `postgres:16-alpine` | none | Application database. Named volume `catraca_pgdata`. Healthcheck: `pg_isready`. |
| `api` | built from `docker/api.Dockerfile` | none (internal `8080`) | axum backend. On start: migrate → seed → listen. Healthcheck: `curl -fsS http://localhost:8080/health`. |
| `web` | built from `docker/web.Dockerfile` | `${CATRACA_PORT:-3000}:80` | nginx. Serves the SPA and proxies `/api/` and `/health` to `api:8080`. Healthcheck: `wget -qO- http://localhost/health`. |
| `test-db` (profile `gates`) | `postgres:16-alpine` | none | Throwaway test database (tmpfs). Used by `cargo test`. |
| `gates` (profile `gates`) | built from `docker/gates.Dockerfile` | none | Runs `scripts/gates-inner.sh` against the bind-mounted working tree. |

`$WEB` = `$API` = `http://localhost:3000`. nginx is the only published port.

```mermaid
graph TD
    U[Browser or curl] -->|":3000"| W["web: nginx"]
    W -->|"/ (static, SPA fallback)"| S["SPA bundle (React)"]
    W -->|"/api/* and /health"| A["api: axum :8080"]
    A --> R["infra/http router"]
    R --> UC["usecase: CheckHealthUseCase"]
    UC --> Q["domain port: SystemQueries"]
    Q --> PG["infra: PgSystemQueries"]
    PG --> D[("db: Postgres 16")]
    M["app main: migrate then seed"] --> D
    M --> SR["infra: SqlSeedRunner"]
    SR -->|"backend/seeds/*.sql"| D
    G["gates container"] --> T[("test-db")]
```

**Start sequence.**
1. `up.sh`: preflight checks, then `docker compose up -d --build --wait`.
2. The `db` service becomes healthy.
3. `api` starts: config → pool → embedded migrations → seed runner (all files) → bind `:8080`. It is healthy only after the seed has finished.
4. `web` waits for `api` to be healthy, then becomes healthy itself.
5. `up.sh` prints the URLs.

## 3. Technical Decisions

| # | Decision | Chosen Approach | Alternative Considered | Trade-off |
|---|---|---|---|---|
| D1 | Backend stack and layout | Rust (edition 2024) Cargo workspace per `ironclad:clean-arch`: axum 0.8, tokio, sqlx 0.8 (postgres, rustls), thiserror in libraries, anyhow only in `app`. | Node/TypeScript monolith | Slower cold Docker build. In return, Cargo enforces the layer boundaries and the project gets the user's established architecture and gates. |
| D2 | SQL access | Runtime-checked sqlx queries (`sqlx::query`, `query_as` with `FromRow` rows). No compile-time `query!` macros. | `query!` with `.sqlx` offline data | Loses compile-time SQL checking, but builds never need a live database or a committed `.sqlx/` cache. That cache would conflict across parallel branches. |
| D3 | Migrations | Embedded with `sqlx::migrate!("./migrations")` and run by the `api` binary on every start. File name: `<YYYYMMDDHHMMSS>_<fNN>_<description>.sql` (e.g. `20261203120000_f01_foundation.sql`). | Separate migration container | Simpler: one binary owns its schema. Timestamps let features in the parallel wave add migrations without version collisions. |
| D4 | Seed pipeline | Plain SQL files in `backend/seeds/`. The `SqlSeedRunner` runs all of them, every time, in lexical order, each in one transaction. It upserts a row per file in `seed_history` (checksum, first/last run, run count). Files must be idempotent (`ON CONFLICT`). Numbering ranges per feature: `000–009` F01, `020–029` F02, `030–039` F03, and so on (`<F-number>0–<F-number>9`). Precomputed password hashes are allowed in seed SQL. | Rust seed module calling use cases | Seeds bypass domain validation, so a seed file must respect domain invariants itself. In return there are no shared Rust files to edit, no merge conflicts between parallel features, and idempotency is easy to audit. |
| D5 | Frontend delivery | React 19 + Vite + TypeScript SPA, built in `docker/web.Dockerfile` and served by nginx 1.27-alpine. nginx proxies `/api/` and `/health` to `api:8080` and falls back to `index.html` for every other path. | axum serving the static bundle | One extra container and config file. Clean separation; same origin, so session cookies (F02) need no CORS. |
| D6 | Gates environment | A Compose profile `gates`. `scripts/gates.sh` runs `docker compose --profile gates run --rm --build gates`, with the working tree bind-mounted at `/workspace`. Cargo registry, `CARGO_TARGET_DIR` and `frontend/node_modules` live in named volumes, so the host tree never gets root-owned build output. `test-db` is a throwaway tmpfs Postgres, removed when the gates finish. | Running on host Node and cargo | Slower first run (image build). Reproducible on any machine with Docker only, and isolated from the running app's data. |
| D7 | Gate stages | `gates-inner.sh` runs **all** stages and prints a summary: `shellcheck`, `rustfmt`, `clippy`, `architecture`, `backend-tests`, `frontend-lint`, `frontend-typecheck`, `frontend-tests`. It exits `1` if any stage failed and lists the failed stage names. | Fail-fast | Takes longer on failure, but one run reports every broken stage, which is better feedback for fix cycles. |
| D8 | Architecture check availability | Copy `check-architecture-rust.mjs` from the `ironclad:clean-arch` skill unchanged to `tools/check-architecture-rust.mjs` and run it with `--cwd=backend`. | Reference the plugin path | Must be re-synced manually if the skill evolves, but the grader's machine has no ironclad plugin and the gates must pass there. |
| D9 | Start robustness | `up.sh` preflight: Docker CLI present and daemon reachable (`docker info`); the host port is free unless our own `web` container holds it. Then `up -d --build --wait --wait-timeout 300`. If waiting fails, it prints the last 50 log lines of `db`, `api` and `web`, runs `docker compose down --remove-orphans` (so no half-started containers remain) and exits `1`. | Let Compose fail on its own | A little more script code. Clear messages, and a clean state after any failure. |
| D10 | Stop semantics | `down.sh` runs `docker compose --profile gates down --remove-orphans`, so app and gates containers and the network are removed. The `catraca_pgdata` volume is kept. `down.sh --volumes` also removes volumes, for a factory reset. Exit code 0 even when nothing is running. | Always wipe volumes | Data survives restarts, so the evaluator's "start again and the seed credentials still work" check also exercises seed idempotency against existing data. |
| D11 | Binary interface | Binary `catraca-api` with subcommands `serve` (default) and `seed` (migrate + seed, then exit). Argument and env parsing live only in `crates/app/src/config.rs`. | Seed only at startup | A small extra command. Lets anyone re-run the seed against a running stack (`docker compose exec api catraca-api seed`) to prove idempotency. |
| D12 | Timezone and locale | Containers set `TZ=America/Sao_Paulo`. The backend stores `timestamptz`. The frontend formats with `Intl` (`pt-BR`, `America/Sao_Paulo`), then replaces non-breaking spaces with regular spaces, so the text matches the PRD exactly (`R$ 350,00`, `05/12/2026 21:00`). | Formatting on the server | Formatters are shared by F03, F05 and F08 from a single module, so the parallel features do not each write their own. |
| D13 | API error envelope | Every JSON error from the backend is `{"error":"<snake_case_code>"}`. `HttpError` in `infra/http/error.rs` is the single mapper. Unknown `/api/*` routes return `404 {"error":"not_found"}`. | Problem+JSON | Matches the partner API contract fixed by the brief, so one envelope serves the internal and the partner APIs. |

**Assumptions (decisions the PRD did not fix, taken during the F01 interview or by best-practice default):**
- A1. Rust toolchain pinned in `backend/rust-toolchain.toml` (a stable version ≥ 1.85, so edition 2024 is supported). The same version is used by the `rust:<version>-bookworm` builder and gates images.
- A2. Node 22 LTS images (`node:22-bookworm-slim`) build the frontend and run the frontend gates. The host's Node is not used by any command.
- A3. Release profile: default `opt-level = 3`, no LTO, `codegen-units = 16`, `strip = true`, to keep the cold build within the 10-minute start budget. The API Dockerfile uses BuildKit cache mounts for the cargo registry and target directory, to speed up rebuilds.
- A4. Fixture and test conventions:
  - Rust unit tests are co-located (`#[cfg(test)] mod tests` as the last item of a file).
  - Rust integration tests live in `backend/crates/<crate>/tests/*.rs` and use `#[sqlx::test]` against `DATABASE_URL`, which points at `test-db` inside the gates container.
  - Static fixtures, if ever needed, live in `backend/tests/fixtures/` (backend) and `frontend/src/test/fixtures/` (frontend).
  - Frontend tests are co-located `*.test.ts(x)`, with setup in `frontend/src/test/setup.ts`.
  - Test-only configuration is passed as environment variables on the `gates` service in `compose.yaml`. No `.env.test` file exists.
  - Fakes are the in-memory implementations in `infra` (clean-arch rule); no mocking library in Rust.
- A5. The frontend uses `fetch` with `credentials: "same-origin"` through `frontend/src/api/client.ts`. No data-fetching library in F01; features may add TanStack Query later if they all agree through this shared client.
- A6. `README.md` is written in Brazilian Portuguese (the grader's language); `AGENTS.md` is in English. Both list the same commands.
- A7. `graft/` (local code-index cache) and other local tool caches are ignored by `.gitignore`.
- A8. The storefront page in F01 is a placeholder ("Eventos à venda" / "Nenhum evento à venda no momento"); F05 replaces its content while keeping the route `/`.

## 4. Component Overview

**Repository root**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `compose.yaml` | New | Environment definition | `name: catraca`; services `db`, `api`, `web`; profile `gates` with `test-db`, `gates`; healthchecks; `depends_on: condition: service_healthy`; named volumes `pgdata`, `cargo-registry`, `cargo-target`, `frontend-node-modules`; all env inline with defaults (no `.env` needed) |
| `scripts/lib/common.sh` | New | Shared shell helpers | `set -euo pipefail` conventions; `log`/`fail` helpers; `require_docker` (CLI present + `docker info` reachable → else "Docker is not running. Start Docker and run the command again."); `compose` wrapper pinned to the repo root |
| `scripts/up.sh` | New | Start command | Preflight (`require_docker`, port check on `${CATRACA_PORT:-3000}` allowing our own `web`), `compose up -d --build --wait --wait-timeout 300`, failure path (logs tail 50 + `compose down --remove-orphans` + exit 1), success banner `Catraca is up` with `WEB=` / `API=` URLs and a pointer to README credentials |
| `scripts/down.sh` | New | Stop command | `compose --profile gates down --remove-orphans` (+ `--volumes` when passed `--volumes`); prints removed resources; exits 0 when nothing ran |
| `scripts/gates.sh` | New | Gates command | `require_docker`; `compose --profile gates run --rm --build gates`; always removes `test-db` afterwards (`compose --profile gates rm -sf test-db`); propagates the gates exit code |
| `scripts/gates-inner.sh` | New | Gate stages (inside container) | Runs each stage, records PASS/FAIL, prints `==> [stage]` headers and a final summary table; exit 1 listing failed stage names |
| `tools/check-architecture-rust.mjs` | New (vendored) | Architecture gate | Copied verbatim from `ironclad:clean-arch/scripts/`; dependency-free Node script |
| `AGENTS.md` | New | Agent entry point | Commands; stack and layout; clean-arch rules summary (19 rules, condensed) and gate list; project rules R01–R13 summary and ticket status vocabulary; conventions (migration/seed naming, error envelope, shared frontend modules, one feature per branch, evaluation reports immutable, implementer ≠ evaluator); artifact map |
| `CLAUDE.md` | New | Tool pointer | `@AGENTS.md` import plus one line: "This project's instructions live in AGENTS.md"; Claude-specific note to invoke `ironclad:clean-arch` before backend structural changes |
| `README.md` | New | Human entry point (pt-BR) | Sections: Como rodar, Endereços, Credenciais, Mapa dos artefatos, Decisões, Regras de entrega; F01 fills commands, prerequisites, addresses, stack decision, artifact map skeleton; marks credentials (F02), partner key (F06), R07/gateway decisions (F04) and parallel-wave PR links as pending |
| `.gitignore`, `.dockerignore`, `.editorconfig` | New | Hygiene | Ignore `backend/target`, `frontend/node_modules`, `frontend/dist`, `graft/`, `.env*`; docker context excludes build outputs and `.git` |

**Containers**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `docker/api.Dockerfile` | New | Backend image | Stage `builder` (`rust:<pinned>-bookworm`, cache mounts, `cargo build --release -p app`); stage `runtime` (`debian:bookworm-slim` + `ca-certificates curl tzdata`, non-root user, `/app/catraca-api`, `/app/seeds`), `ENTRYPOINT ["/app/catraca-api"]`, `CMD ["serve"]` |
| `docker/web.Dockerfile` | New | Frontend image | Stage `build` (`node:22-bookworm-slim`, `npm ci`, `npm run build`); stage `runtime` (`nginx:1.27-alpine`, copies `dist/` and `nginx.conf`) |
| `docker/nginx.conf` | New | Reverse proxy | `location /api/` and `location = /health` → `proxy_pass http://api:8080` with `Host`, `X-Forwarded-For`, `X-Forwarded-Proto`; `location /` → `try_files $uri /index.html`; `client_max_body_size 1m`; gzip for js/css/json |
| `docker/gates.Dockerfile` | New | Gates image | `rust:<pinned>-bookworm` + `rustfmt` + `clippy` components; Node 22 copied from `node:22-bookworm-slim`; `shellcheck` from apt; workdir `/workspace` |

**Backend (`backend/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `backend/Cargo.toml` | New | Workspace manifest | `members = ["crates/*"]`; `[workspace.dependencies]` (axum, tokio, sqlx, serde, serde_json, thiserror, anyhow, async-trait, chrono, uuid, tracing, tracing-subscriber, tower, tower-http, sha2); `[workspace.lints]` per clean-arch (`unsafe_code=forbid`, deny `unwrap_used`, `expect_used`, `todo`, `dbg_macro`, `print_stdout`, `print_stderr`); release profile (A3) |
| `backend/clippy.toml`, `backend/rust-toolchain.toml` | New | Lint config, toolchain pin | Tests may unwrap; `std::env::var*` disallowed outside `config.rs`; toolchain + components `rustfmt`, `clippy` |
| `backend/migrations/20261203120000_f01_foundation.sql` | New | Schema bootstrap | Creates `seed_history` and `app_meta` (§6) |
| `backend/seeds/000_f01_bootstrap.sql` | New | Bootstrap seed | Upserts `app_meta('seed_version','1')` — proves the pipeline end-to-end and its idempotency |
| `backend/crates/domain/src/lib.rs`, `shared/{mod.rs,id.rs,errors.rs}` | New | Domain core | `Id<T>` phantom-typed IDs (prefix support for later `evt_`/`tkt_` ids is a feature concern), `AppError` + `ErrorKind` (`Invalid`, `NotFound`, `Conflict`, `Forbidden`, `Unauthorized`, `Unavailable`, `Internal`) |
| `backend/crates/domain/src/system/{mod.rs, system_queries.rs}` | New | Health port | `trait SystemQueries: Send + Sync { async fn database_status(&self) -> Result<DatabaseStatus, AppError> }`, read model `DatabaseStatus { Up, Down }` |
| `backend/crates/usecase/src/system/check_health.rs` | New | Health use case | `CheckHealthUseCase::execute(()) -> CheckHealthOutput { status: "ok" }` or `AppError` of kind `Unavailable` when the database is down |
| `backend/crates/infra/src/queries/system/{pg_system_queries.rs, in_memory_system_queries.rs}` | New | Health adapters | `SELECT 1` with a 2 s timeout; in-memory fake with a settable status for tests |
| `backend/crates/infra/src/http/{mod.rs, router.rs, error.rs, extract.rs}` | New | HTTP plumbing | `HttpDeps` (one field per use case), `build_router` merges feature routes + `/api` JSON 404 fallback; `HttpError` the single status mapper producing `{"error": code}`; `ApiJson` extractor mapping JSON rejections to `422 {"error":"invalid_request"}` (reused by later features) |
| `backend/crates/infra/src/http/system/{check_health_handler.rs, system_routes.rs}` | New | Health route | `GET /health` |
| `backend/crates/infra/src/persistence/{mod.rs, db_error.rs, seed_runner.rs}` | New | DB plumbing + seed | `SqlSeedRunner::new(pool, dir).run()` → lists `*.sql`, sorts lexically, per file: transaction, `raw_sql` execute, upsert `seed_history` (sha256 checksum, `run_count + 1`), commit; error includes the file name; returns a report (files run) |
| `backend/crates/app/src/{main.rs, config.rs}` | New | Composition root | `Config::from_env_and_args()` (`DATABASE_URL` required, `PORT` default 8080, `SEEDS_DIR` default `/app/seeds`, subcommand `serve`/`seed`); main: tracing init → pool → `sqlx::migrate!` → seed runner → (serve) router + `axum::serve(..).with_graceful_shutdown(SIGTERM/SIGINT)` |

**Frontend (`frontend/`)**

| File Path | New/Modified | Purpose | Key Responsibilities |
|---|---|---|---|
| `frontend/package.json`, `package-lock.json` | New | Manifest | Scripts: `dev`, `build`, `lint` (eslint), `typecheck` (`tsc -b --noEmit` or `tsc --noEmit -p`), `test` (`vitest run`); deps react, react-dom, react-router; dev deps vite, typescript, vitest, jsdom, @testing-library/react, @testing-library/user-event, eslint + typescript-eslint + react-hooks plugin |
| `frontend/vite.config.ts`, `tsconfig*.json`, `eslint.config.js`, `index.html` | New | Tooling | Vite dev proxy `/api` and `/health` → `http://localhost:3000`; strict TS; `<html lang="pt-BR">`, `<title>Catraca</title>` |
| `frontend/src/main.tsx`, `src/App.tsx` | New | Entry + routes | `createBrowserRouter` with `AppLayout`; routes `/` → `StorefrontPage`, `*` → `NotFoundPage`; route table is the single registration point later features extend |
| `frontend/src/layout/AppLayout.tsx` | New | Shell | Header with "Catraca" link to `/` and a right-side slot for auth links (F02 fills); `<main>` outlet |
| `frontend/src/pages/StorefrontPage.tsx` | New | Placeholder | Heading "Eventos à venda"; empty state "Nenhum evento à venda no momento" |
| `frontend/src/pages/NotFoundPage.tsx` | New | 404 | "Página não encontrada" + link "Voltar para a vitrine" |
| `frontend/src/api/client.ts` | New | API client | `apiGet/apiPost/...` JSON helpers, `credentials: "same-origin"`, throws `ApiError { status, code }` parsed from `{"error"}` |
| `frontend/src/format/money.ts`, `format/datetime.ts` | New | Shared formatters | `formatBRL(cents)` → `R$ 1.234,56`; `formatDateTime(iso)` → `05/12/2026 21:00` in `America/Sao_Paulo`; `parseBRLInput("100,00")` → 10000 cents (used by F03) |
| `frontend/src/styles.css` | New | Base styles | Minimal readable defaults; no design system |
| `frontend/src/test/setup.ts` | New | Test setup | jest-dom matchers, cleanup |

**Database**

| Migration File | Tables Affected | Operation | Notes |
|---|---|---|---|
| `20261203120000_f01_foundation.sql` | `seed_history`, `app_meta` | CREATE | Infra-only tables; no domain data |

## 5. API Contracts

**Endpoint: Health check**
- **Method:** GET
- **Path:** `/health` (reachable at `$WEB/health` through nginx)
- **Authentication:** none

**Response (Success - 200):**

| Field | Type | Description |
|---|---|---|
| `status` | `string` | Always `"ok"` when the backend is up and the database answers |

```json
{ "status": "ok" }
```

**Response (Database unreachable - 503):** standard error envelope.

```json
{ "error": "unavailable" }
```

**Error Codes:**

| Code | HTTP Status | Description |
|---|---|---|
| `unavailable` | 503 | Database did not answer `SELECT 1` within 2 s |

**Fallback: unknown API route**
- **Method:** any
- **Path:** `/api/*` not matched by any registered route
- **Response:** `404`, `Content-Type: application/json`

```json
{ "error": "not_found" }
```

**Error envelope convention (all later features):** errors are `{"error":"<code>"}` with a snake_case code. Shape errors from the `ApiJson` extractor are `422 {"error":"invalid_request"}`. Status codes are chosen only in `infra/http/error.rs`.

**SPA routes (nginx):** `GET /` and any non-`/api/`, non-`/health` path that is not a static asset return `200 text/html` (`index.html`). Client-side routing decides what to render.

## 6. Data Model

**Table: `seed_history`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `name` | `text` | No | - | Seed file name, e.g. `000_f01_bootstrap.sql` (PK) |
| `checksum` | `text` | No | - | SHA-256 hex of the file content at the last run |
| `first_run_at` | `timestamptz` | No | `now()` | First successful run |
| `last_run_at` | `timestamptz` | No | `now()` | Most recent successful run |
| `run_count` | `integer` | No | `1` | Successful runs so far |

**Constraints:**

| Constraint | Type | Definition | Purpose |
|---|---|---|---|
| `seed_history_pkey` | PRIMARY KEY | `name` | One row per seed file |
| `seed_history_run_count_check` | CHECK | `run_count >= 1` | Sanity |

**Table: `app_meta`**

| Column | Type | Nullable | Default | Description |
|---|---|---|---|---|
| `key` | `text` | No | - | Setting key (PK) |
| `value` | `text` | No | - | Setting value |
| `updated_at` | `timestamptz` | No | `now()` | Last change |

**Migration Example:**

```sql
CREATE TABLE seed_history (
    name         TEXT PRIMARY KEY,
    checksum     TEXT NOT NULL,
    first_run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_run_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    run_count    INTEGER NOT NULL DEFAULT 1 CHECK (run_count >= 1)
);

CREATE TABLE app_meta (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

**Seed example (`backend/seeds/000_f01_bootstrap.sql`):**

```sql
INSERT INTO app_meta (key, value) VALUES ('seed_version', '1')
ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now();
```

**Seed-runner bookkeeping (per file, same transaction as the file):**

```sql
INSERT INTO seed_history (name, checksum) VALUES ($1, $2)
ON CONFLICT (name) DO UPDATE
  SET checksum = EXCLUDED.checksum, last_run_at = now(), run_count = seed_history.run_count + 1;
```

## 7. Testing Strategy

**Test File Structure:**

| Test File | Test Type | Target | Coverage Goal |
|---|---|---|---|
| `backend/crates/usecase/src/system/check_health.rs` (`mod tests`) | Unit | `CheckHealthUseCase` with `InMemorySystemQueries` | 100% of branches |
| `backend/crates/infra/src/http/error.rs` (`mod tests`) | Unit | `HttpError` status/body mapping | every `ErrorKind` |
| `backend/crates/infra/tests/health_http.rs` | Integration (router, in-memory) | `GET /health`, `/api/*` fallback via `tower::ServiceExt::oneshot` | all routes in F01 |
| `backend/crates/infra/tests/seed_runner.rs` | Integration (`#[sqlx::test]`, real Postgres) | `SqlSeedRunner` | ordering, idempotency, failure |
| `backend/crates/infra/tests/pg_system_queries.rs` | Integration (`#[sqlx::test]`) | `PgSystemQueries` | up path |
| `frontend/src/App.test.tsx` | Component | routing + layout | both routes |
| `frontend/src/format/money.test.ts`, `datetime.test.ts` | Unit | formatters | all documented examples |
| `frontend/src/api/client.test.ts` | Unit | `ApiError` parsing | success + error |

**Backend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `check_health_returns_ok_when_database_up` | fake status Up | output `status == "ok"` |
| `check_health_fails_unavailable_when_database_down` | fake status Down | `AppError` kind `Unavailable` |
| `http_error_maps_each_kind_to_status` | table-driven | Invalid→422, NotFound→404, Conflict→409, Forbidden→403, Unauthorized→401, Unavailable→503, Internal→500; body `{"error": code}` |
| `get_health_returns_200_ok_json` | router oneshot | 200, `content-type: application/json`, body `{"status":"ok"}` |
| `get_health_returns_503_when_database_down` | router with Down fake | 503, body `{"error":"unavailable"}` |
| `unknown_api_route_returns_json_404` | `GET /api/nope` | 404, body `{"error":"not_found"}` |
| `seed_runner_runs_files_in_lexical_order` | temp dir with `010_b.sql`, `001_a.sql` writing to a scratch table | rows inserted in a→b order |
| `seed_runner_is_idempotent_on_second_run` | run twice over the bootstrap seed | no error; `app_meta` has 1 `seed_version` row; `seed_history.run_count == 2` |
| `seed_runner_rolls_back_failing_file_and_names_it` | dir with a valid file + `005_broken.sql` (invalid SQL) | error message contains `005_broken.sql`; broken file's partial writes absent; no `seed_history` row for it |
| `seed_runner_records_checksum` | run once | `seed_history.checksum` equals sha256 of content |
| `pg_system_queries_reports_up` | real pool | `DatabaseStatus::Up` |

**Frontend test functions:**

| Test Function | Description | Assertions |
|---|---|---|
| `renders layout header and storefront placeholder at /` | MemoryRouter at `/` | "Catraca" link; heading "Eventos à venda"; "Nenhum evento à venda no momento" |
| `renders not-found page on unknown route` | MemoryRouter at `/rota-inexistente` | "Página não encontrada"; link to `/` |
| `formatBRL formats cents in pt-BR` | 35000, 123456, 0 | `R$ 350,00`, `R$ 1.234,56`, `R$ 0,00` (regular space) |
| `parseBRLInput accepts comma, dot and integer` | `"100"`, `"100,00"`, `"100.00"`, `"1.234,56"` | 10000, 10000, 10000, 123456; invalid → `null` |
| `formatDateTime renders Sao Paulo local time` | `2026-12-05T21:00:00-03:00`, `2026-12-06T00:00:00Z` | `05/12/2026 21:00`, `05/12/2026 21:00` |
| `apiGet throws ApiError with status and code` | stubbed fetch 404 `{"error":"not_found"}` | `ApiError.status == 404`, `.code == "not_found"` |

**Harness checks (not unit tests):** `shellcheck` over `scripts/*.sh scripts/lib/*.sh` in the gates; the start/stop/restart/gates behaviors are exercised end-to-end by running the scripts themselves against Docker.
