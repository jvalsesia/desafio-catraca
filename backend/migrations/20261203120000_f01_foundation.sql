-- F01 foundation: infrastructure tables only, no domain data.

-- One row per seed file in backend/seeds/, upserted by the seed runner in the
-- same transaction as the file itself.
CREATE TABLE seed_history (
    name         TEXT PRIMARY KEY,
    checksum     TEXT NOT NULL,
    first_run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_run_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    run_count    INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT seed_history_run_count_check CHECK (run_count >= 1)
);

-- Small key/value store for application-level settings.
CREATE TABLE app_meta (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
