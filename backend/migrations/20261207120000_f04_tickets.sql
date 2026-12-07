-- F04 ticketing core: tickets and their scheduled payment answers.
CREATE TABLE tickets (
    id               TEXT PRIMARY KEY CONSTRAINT tickets_id_format_check CHECK (id ~ '^tkt_[a-z0-9]{10}$'),
    code             TEXT NOT NULL CONSTRAINT tickets_code_format_check
                         CHECK (code ~ '^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{8}$'),
    event_id         TEXT NOT NULL CONSTRAINT tickets_event_id_fkey REFERENCES events (id) ON DELETE RESTRICT,
    status           TEXT NOT NULL CONSTRAINT tickets_status_check
                         CHECK (status IN ('pending', 'confirmed', 'declined', 'cancelled', 'refunded')),
    channel          TEXT NOT NULL,
    buyer_user_id    UUID CONSTRAINT tickets_buyer_user_id_fkey REFERENCES users (id) ON DELETE RESTRICT,
    buyer_email      TEXT,
    price_paid_cents BIGINT NOT NULL CONSTRAINT tickets_price_paid_check CHECK (price_paid_cents BETWEEN 1 AND 10000000),
    checked_in       BOOLEAN NOT NULL DEFAULT false,
    checked_in_at    TIMESTAMPTZ,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT tickets_code_key UNIQUE (code),
    CONSTRAINT tickets_channel_buyer_check CHECK (
        (channel = 'storefront' AND buyer_user_id IS NOT NULL AND buyer_email IS NULL)
        OR (channel = 'partner' AND buyer_email IS NOT NULL AND buyer_user_id IS NULL)),
    CONSTRAINT tickets_checked_in_check CHECK (
        checked_in = (checked_in_at IS NOT NULL)
        AND (NOT checked_in OR status IN ('confirmed', 'refunded')))
);

CREATE INDEX tickets_event_status_idx ON tickets (event_id, status);
CREATE INDEX tickets_buyer_user_created_idx ON tickets (buyer_user_id, created_at DESC);

CREATE TABLE payment_attempts (
    ticket_id  TEXT PRIMARY KEY CONSTRAINT payment_attempts_ticket_id_fkey REFERENCES tickets (id) ON DELETE CASCADE,
    card_last4 TEXT NOT NULL CONSTRAINT payment_attempts_card_last4_check CHECK (card_last4 ~ '^[0-9]{4}$'),
    decision   TEXT NOT NULL CONSTRAINT payment_attempts_decision_check CHECK (decision IN ('approve', 'decline')),
    due_at     TIMESTAMPTZ NOT NULL,
    applied_at TIMESTAMPTZ,
    outcome    TEXT CONSTRAINT payment_attempts_outcome_check CHECK (outcome IN ('confirmed', 'declined', 'ignored')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT payment_attempts_applied_check CHECK ((applied_at IS NULL) = (outcome IS NULL))
);

CREATE INDEX payment_attempts_due_idx ON payment_attempts (due_at) WHERE applied_at IS NULL;
