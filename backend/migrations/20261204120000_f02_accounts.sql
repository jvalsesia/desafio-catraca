-- F02 accounts and access: accounts and their server-side sessions.

CREATE TABLE users (
    id            UUID PRIMARY KEY,
    name          TEXT NOT NULL CONSTRAINT users_name_length_check CHECK (char_length(name) BETWEEN 2 AND 100),
    -- Stored lowercased, which makes the unique index case-insensitive.
    email         TEXT NOT NULL CONSTRAINT users_email_lowercase_check CHECK (email = lower(email)),
    role          TEXT NOT NULL CONSTRAINT users_role_check CHECK (role IN ('participant', 'organizer')),
    password_hash TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX users_email_key ON users (email);

-- One row per logged-in browser. Only the SHA-256 of the cookie token is kept.
CREATE TABLE sessions (
    token_hash   TEXT PRIMARY KEY,
    user_id      UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_last_seen_at_idx ON sessions (last_seen_at);
