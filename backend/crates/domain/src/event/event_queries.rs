use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::event_entity::EventId;
use super::event_status_vo::EventStatus;
use crate::account::UserId;
use crate::shared::errors::AppError;
use crate::shared::pagination::{PageInput, PageOutput};

/// An event as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSummary {
    pub id: EventId,
    pub name: String,
    pub starts_at: DateTime<Utc>,
    pub venue: String,
    pub status: EventStatus,
}

/// Everything about one event, with who owns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventView {
    pub id: EventId,
    pub owner_id: UserId,
    pub name: String,
    pub starts_at: DateTime<Utc>,
    pub venue: String,
    pub capacity: i32,
    pub price_cents: i64,
    pub status: EventStatus,
    pub created_at: DateTime<Utc>,
    pub cancelled_at: Option<DateTime<Utc>>,
}

/// Read-side port for events.
#[async_trait]
pub trait EventQueries: Send + Sync {
    /// The events of one organizer, ordered by start, then creation, then id.
    async fn list_owned(
        &self,
        owner_id: UserId,
        page: &PageInput,
    ) -> Result<PageOutput<EventSummary>, AppError>;
    async fn find_by_id(&self, id: &EventId) -> Result<Option<EventView>, AppError>;
}
