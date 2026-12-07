use chrono::{DateTime, Utc};
use domain::account::UserId;
use domain::event::EventId;
use domain::ticket::{SalesChannel, TicketCode, TicketError, TicketId, TicketStatus, TicketView};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct TicketViewRow {
    id: String,
    code: String,
    event_id: String,
    status: String,
    checked_in: bool,
    checked_in_at: Option<DateTime<Utc>>,
    price_paid_cents: i64,
    channel: String,
    buyer_user_id: Option<Uuid>,
    buyer_email: Option<String>,
    created_at: DateTime<Utc>,
}

impl TryFrom<TicketViewRow> for TicketView {
    type Error = TicketError;

    fn try_from(row: TicketViewRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: TicketId::from_trusted(row.id),
            code: TicketCode::from_trusted(row.code),
            event_id: EventId::from_trusted(row.event_id),
            status: TicketStatus::create(&row.status)?,
            checked_in: row.checked_in,
            checked_in_at: row.checked_in_at,
            price_paid_cents: row.price_paid_cents,
            channel: SalesChannel::create(&row.channel)?,
            buyer_user_id: row.buyer_user_id.map(UserId::from_uuid),
            buyer_email: row.buyer_email,
            created_at: row.created_at,
        })
    }
}
