use chrono::{DateTime, Utc};
use domain::account::{Email, UserId};
use domain::event::EventId;
use domain::event::Price;
use domain::ticket::{
    Buyer, Purchase, SalesChannel, Ticket, TicketCode, TicketError, TicketId, TicketStatus,
};
use uuid::Uuid;

/// The columns every ticket read selects, in this row's field order.
pub(super) const COLUMNS: &str = "id, code, event_id, status, channel, buyer_user_id, \
     buyer_email, price_paid_cents, checked_in_at, created_at";

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct TicketRow {
    id: String,
    code: String,
    event_id: String,
    status: String,
    channel: String,
    buyer_user_id: Option<Uuid>,
    buyer_email: Option<String>,
    price_paid_cents: i64,
    checked_in_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl TryFrom<TicketRow> for Ticket {
    type Error = TicketError;

    fn try_from(row: TicketRow) -> Result<Self, Self::Error> {
        let buyer = Buyer::create(
            SalesChannel::create(&row.channel)?,
            row.buyer_user_id.map(UserId::from_uuid),
            row.buyer_email.map(Email::from_trusted),
        )?;
        let purchase = Purchase::create(
            EventId::from_trusted(row.event_id),
            buyer,
            Price::from_trusted(row.price_paid_cents),
            row.created_at,
        );
        Ok(Self::restore(
            TicketId::from_trusted(row.id),
            TicketCode::from_trusted(row.code),
            TicketStatus::create(&row.status)?,
            purchase,
            row.checked_in_at,
        ))
    }
}
