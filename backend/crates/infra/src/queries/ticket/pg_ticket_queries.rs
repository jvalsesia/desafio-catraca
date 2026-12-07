use async_trait::async_trait;
use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::ticket::{OccupiedSeats, TicketId, TicketQueries, TicketView};
use sqlx::PgPool;

use super::ticket_view_row::TicketViewRow;
use crate::persistence::db_error::db_error;

const OCCUPIED_SEATS: &str = "SELECT count(*) FROM tickets \
     WHERE event_id = $1 AND status IN ('pending', 'confirmed')";

const FIND_BY_ID: &str = "SELECT id, code, event_id, status, checked_in, checked_in_at, \
     price_paid_cents, channel, buyer_user_id, buyer_email, created_at \
     FROM tickets WHERE id = $1";

pub struct PgTicketQueries {
    pool: PgPool,
}

impl PgTicketQueries {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TicketQueries for PgTicketQueries {
    async fn occupied_seats(&self, event_id: &EventId) -> Result<OccupiedSeats, AppError> {
        let count: i64 = sqlx::query_scalar(OCCUPIED_SEATS)
            .bind(event_id.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(OccupiedSeats::create(count)?)
    }

    async fn find_by_id(&self, id: &TicketId) -> Result<Option<TicketView>, AppError> {
        let row = sqlx::query_as::<_, TicketViewRow>(FIND_BY_ID)
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(TicketView::try_from).transpose()?)
    }
}
