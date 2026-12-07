-- F03 event management: events owned by organizers.
CREATE TABLE events (
    id           TEXT PRIMARY KEY CONSTRAINT events_id_format_check CHECK (id ~ '^evt_[a-z0-9]{10}$'),
    owner_id     UUID NOT NULL CONSTRAINT events_owner_id_fkey REFERENCES users (id) ON DELETE RESTRICT,
    name         TEXT NOT NULL CONSTRAINT events_name_length_check CHECK (char_length(name) BETWEEN 3 AND 120),
    starts_at    TIMESTAMPTZ NOT NULL,
    venue        TEXT NOT NULL CONSTRAINT events_venue_length_check CHECK (char_length(venue) BETWEEN 3 AND 200),
    capacity     INTEGER NOT NULL CONSTRAINT events_capacity_check CHECK (capacity BETWEEN 1 AND 100000),
    price_cents  BIGINT NOT NULL CONSTRAINT events_price_cents_check CHECK (price_cents BETWEEN 1 AND 10000000),
    status       TEXT NOT NULL CONSTRAINT events_status_check CHECK (status IN ('draft', 'published', 'cancelled')),
    cancelled_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT events_cancelled_at_check CHECK ((status = 'cancelled') = (cancelled_at IS NOT NULL))
);

-- The organizer's list, in its display order.
CREATE INDEX events_owner_starts_at_idx ON events (owner_id, starts_at, created_at, id);
-- Published listings (storefront and partner API).
CREATE INDEX events_status_starts_at_idx ON events (status, starts_at);
