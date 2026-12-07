use chrono::{DateTime, Utc};
use domain::event::{Capacity, EventId, EventStatus};
use domain::shared::errors::AppError;
use domain::storefront::{StorefrontEventView, StorefrontTicketView};
use domain::ticket::{OccupiedSeats, TicketCode, TicketId, TicketStatus};

/// A published event with the count of its `pending` and `confirmed` tickets.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct StorefrontEventRow {
    id: String,
    name: String,
    starts_at: DateTime<Utc>,
    venue: String,
    capacity: i32,
    price_cents: i64,
    status: String,
    occupied: i64,
}

/// A ticket joined to its event.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct StorefrontTicketRow {
    id: String,
    code: String,
    status: String,
    created_at: DateTime<Utc>,
    event_id: String,
    event_name: String,
    event_starts_at: DateTime<Utc>,
    event_venue: String,
}

impl TryFrom<StorefrontEventRow> for StorefrontEventView {
    type Error = AppError;

    fn try_from(row: StorefrontEventRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: EventId::from_trusted(row.id),
            name: row.name,
            starts_at: row.starts_at,
            venue: row.venue,
            price_cents: row.price_cents,
            capacity: Capacity::from_trusted(row.capacity),
            status: EventStatus::create(&row.status)?,
            occupied: OccupiedSeats::create(row.occupied)?,
        })
    }
}

impl TryFrom<StorefrontTicketRow> for StorefrontTicketView {
    type Error = AppError;

    fn try_from(row: StorefrontTicketRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: TicketId::from_trusted(row.id),
            code: TicketCode::from_trusted(row.code),
            status: TicketStatus::create(&row.status)?,
            created_at: row.created_at,
            event_id: EventId::from_trusted(row.event_id),
            event_name: row.event_name,
            event_starts_at: row.event_starts_at,
            event_venue: row.event_venue,
        })
    }
}
