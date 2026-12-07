use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::occupied_seats_vo::OccupiedSeats;
use super::sales_channel_vo::SalesChannel;
use super::ticket_code_vo::TicketCode;
use super::ticket_entity::TicketId;
use super::ticket_status_vo::TicketStatus;
use crate::account::UserId;
use crate::event::EventId;
use crate::shared::errors::AppError;

/// Everything about one ticket, as the storefront, the partner API, check-in
/// and the dashboard read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketView {
    pub id: TicketId,
    pub code: TicketCode,
    pub event_id: EventId,
    pub status: TicketStatus,
    pub checked_in: bool,
    pub checked_in_at: Option<DateTime<Utc>>,
    pub price_paid_cents: i64,
    pub channel: SalesChannel,
    pub buyer_user_id: Option<UserId>,
    pub buyer_email: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Read-side port for tickets.
#[async_trait]
pub trait TicketQueries: Send + Sync {
    /// Seats held by `pending` and `confirmed` tickets of the event.
    async fn occupied_seats(&self, event_id: &EventId) -> Result<OccupiedSeats, AppError>;
    async fn find_by_id(&self, id: &TicketId) -> Result<Option<TicketView>, AppError>;
}
