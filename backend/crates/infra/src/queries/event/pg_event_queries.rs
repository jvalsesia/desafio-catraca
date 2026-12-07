use async_trait::async_trait;
use domain::account::UserId;
use domain::event::{EventId, EventQueries, EventSummary, EventView};
use domain::shared::errors::AppError;
use domain::shared::pagination::{PageInput, PageOutput};
use sqlx::PgPool;

use super::event_view_row::{EventSummaryRow, EventViewRow};
use crate::persistence::db_error::db_error;

const LIST_OWNED: &str = "SELECT id, name, starts_at, venue, status FROM events \
     WHERE owner_id = $1 ORDER BY starts_at, created_at, id LIMIT $2 OFFSET $3";

const COUNT_OWNED: &str = "SELECT count(*) FROM events WHERE owner_id = $1";

const FIND_BY_ID: &str = "SELECT id, owner_id, name, starts_at, venue, capacity, price_cents, \
     status, created_at, cancelled_at FROM events WHERE id = $1";

pub struct PgEventQueries {
    pool: PgPool,
}

impl PgEventQueries {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EventQueries for PgEventQueries {
    async fn list_owned(
        &self,
        owner_id: UserId,
        page: &PageInput,
    ) -> Result<PageOutput<EventSummary>, AppError> {
        let total: i64 = sqlx::query_scalar(COUNT_OWNED)
            .bind(owner_id.as_uuid())
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        let rows = sqlx::query_as::<_, EventSummaryRow>(LIST_OWNED)
            .bind(owner_id.as_uuid())
            .bind(i64::from(page.page_size()))
            .bind(i64::try_from(page.offset()).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(db_error)?;
        let items = rows
            .into_iter()
            .map(EventSummary::try_from)
            .collect::<Result<_, _>>()?;
        Ok(PageOutput {
            items,
            page: page.page(),
            page_size: page.page_size(),
            total: total.unsigned_abs(),
        })
    }

    async fn find_by_id(&self, id: &EventId) -> Result<Option<EventView>, AppError> {
        let row = sqlx::query_as::<_, EventViewRow>(FIND_BY_ID)
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(EventView::try_from).transpose()?)
    }
}
