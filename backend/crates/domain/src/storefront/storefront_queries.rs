use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::account::UserId;
use crate::event::{Capacity, EventId, EventStatus};
use crate::shared::errors::AppError;
use crate::ticket::{OccupiedSeats, TicketCode, TicketId, TicketStatus};

/// A published event with the seats its tickets hold, as the storefront reads
/// it. The use case turns `occupied` into the seats left (R05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorefrontEventView {
    pub id: EventId,
    pub name: String,
    pub starts_at: DateTime<Utc>,
    pub venue: String,
    pub price_cents: i64,
    pub capacity: Capacity,
    pub status: EventStatus,
    pub occupied: OccupiedSeats,
}

/// One storefront ticket of a buyer, joined to its event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorefrontTicketView {
    pub id: TicketId,
    pub code: TicketCode,
    pub status: TicketStatus,
    pub created_at: DateTime<Utc>,
    pub event_id: EventId,
    pub event_name: String,
    pub event_starts_at: DateTime<Utc>,
    pub event_venue: String,
}

/// Read-side port of the storefront. It takes no lock: a seat taken a moment
/// later is caught by the purchase, never by a page (R07).
#[async_trait]
pub trait StorefrontQueries: Send + Sync {
    /// Published events, ordered by start, then creation, then id.
    async fn list_published(&self) -> Result<Vec<StorefrontEventView>, AppError>;
    /// The event only if it is published.
    async fn find_published(&self, id: &EventId) -> Result<Option<StorefrontEventView>, AppError>;
    /// The buyer's tickets of the storefront channel, newest first. Partner
    /// tickets never match.
    async fn list_tickets_of(
        &self,
        buyer_id: UserId,
    ) -> Result<Vec<StorefrontTicketView>, AppError>;
}
