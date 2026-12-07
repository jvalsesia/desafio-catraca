use chrono::{DateTime, Utc};
use domain::account::UserId;
use domain::event::{
    Capacity, Event, EventDetails, EventError, EventId, EventName, EventStatus, Price, StartsAt,
    Venue,
};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct EventRow {
    id: String,
    owner_id: Uuid,
    name: String,
    starts_at: DateTime<Utc>,
    venue: String,
    capacity: i32,
    price_cents: i64,
    status: String,
    cancelled_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<EventRow> for Event {
    type Error = EventError;

    fn try_from(row: EventRow) -> Result<Self, Self::Error> {
        let details = EventDetails::from_trusted(
            EventName::from_trusted(row.name),
            StartsAt::from_trusted(row.starts_at),
            Venue::from_trusted(row.venue),
            Capacity::from_trusted(row.capacity),
            Price::from_trusted(row.price_cents),
        );
        Ok(Self::restore(
            EventId::from_trusted(row.id),
            UserId::from_uuid(row.owner_id),
            details,
            EventStatus::create(&row.status)?,
            row.cancelled_at,
            row.created_at,
            row.updated_at,
        ))
    }
}
