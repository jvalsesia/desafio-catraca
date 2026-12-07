use async_trait::async_trait;
use domain::account::UserId;
use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::storefront::{StorefrontEventView, StorefrontQueries, StorefrontTicketView};
use sqlx::PgPool;

use super::storefront_row::{StorefrontEventRow, StorefrontTicketRow};
use crate::persistence::db_error::db_error;

const LIST_PUBLISHED: &str = "SELECT e.id, e.name, e.starts_at, e.venue, e.capacity, \
     e.price_cents, e.status, \
     (SELECT count(*) FROM tickets t \
       WHERE t.event_id = e.id AND t.status IN ('pending', 'confirmed')) AS occupied \
     FROM events e WHERE e.status = 'published' \
     ORDER BY e.starts_at, e.created_at, e.id";

const FIND_PUBLISHED: &str = "SELECT e.id, e.name, e.starts_at, e.venue, e.capacity, \
     e.price_cents, e.status, \
     (SELECT count(*) FROM tickets t \
       WHERE t.event_id = e.id AND t.status IN ('pending', 'confirmed')) AS occupied \
     FROM events e WHERE e.status = 'published' AND e.id = $1";

const LIST_TICKETS_OF: &str = "SELECT t.id, t.code, t.status, t.created_at, \
     e.id AS event_id, e.name AS event_name, e.starts_at AS event_starts_at, \
     e.venue AS event_venue \
     FROM tickets t JOIN events e ON e.id = t.event_id \
     WHERE t.buyer_user_id = $1 AND t.channel = 'storefront' \
     ORDER BY t.created_at DESC, t.id DESC";

pub struct PgStorefrontQueries {
    pool: PgPool,
}

impl PgStorefrontQueries {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StorefrontQueries for PgStorefrontQueries {
    async fn list_published(&self) -> Result<Vec<StorefrontEventView>, AppError> {
        let rows = sqlx::query_as::<_, StorefrontEventRow>(LIST_PUBLISHED)
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        rows.into_iter()
            .map(StorefrontEventView::try_from)
            .collect()
    }

    async fn find_published(&self, id: &EventId) -> Result<Option<StorefrontEventView>, AppError> {
        let row = sqlx::query_as::<_, StorefrontEventRow>(FIND_PUBLISHED)
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        row.map(StorefrontEventView::try_from).transpose()
    }

    async fn list_tickets_of(
        &self,
        buyer_id: UserId,
    ) -> Result<Vec<StorefrontTicketView>, AppError> {
        let rows = sqlx::query_as::<_, StorefrontTicketRow>(LIST_TICKETS_OF)
            .bind(buyer_id.as_uuid())
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        rows.into_iter()
            .map(StorefrontTicketView::try_from)
            .collect()
    }
}
