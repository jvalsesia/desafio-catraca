use chrono::{DateTime, Utc};
use domain::account::UserId;
use domain::event::{EventError, EventId, EventStatus, EventSummary, EventView};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct EventSummaryRow {
    id: String,
    name: String,
    starts_at: DateTime<Utc>,
    venue: String,
    status: String,
}

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct EventViewRow {
    id: String,
    owner_id: Uuid,
    name: String,
    starts_at: DateTime<Utc>,
    venue: String,
    capacity: i32,
    price_cents: i64,
    status: String,
    created_at: DateTime<Utc>,
    cancelled_at: Option<DateTime<Utc>>,
}

impl TryFrom<EventSummaryRow> for EventSummary {
    type Error = EventError;

    fn try_from(row: EventSummaryRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: EventId::from_trusted(row.id),
            name: row.name,
            starts_at: row.starts_at,
            venue: row.venue,
            status: EventStatus::create(&row.status)?,
        })
    }
}

impl TryFrom<EventViewRow> for EventView {
    type Error = EventError;

    fn try_from(row: EventViewRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: EventId::from_trusted(row.id),
            owner_id: UserId::from_uuid(row.owner_id),
            name: row.name,
            starts_at: row.starts_at,
            venue: row.venue,
            capacity: row.capacity,
            price_cents: row.price_cents,
            status: EventStatus::create(&row.status)?,
            created_at: row.created_at,
            cancelled_at: row.cancelled_at,
        })
    }
}
