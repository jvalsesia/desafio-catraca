use async_trait::async_trait;
use domain::event::{Event, EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;
use sqlx::PgPool;

use super::event_row::EventRow;
use crate::persistence::db_error::db_error;
use crate::persistence::pg_unit_of_work::PgTransaction;

const FIND_BY_ID: &str = "SELECT id, owner_id, name, starts_at, venue, capacity, price_cents, \
     status, cancelled_at, created_at, updated_at FROM events WHERE id = $1";

const FIND_BY_ID_FOR_UPDATE: &str = "SELECT id, owner_id, name, starts_at, venue, capacity, \
     price_cents, status, cancelled_at, created_at, updated_at FROM events WHERE id = $1 \
     FOR UPDATE";

/// The owner and the creation time never change.
const UPSERT: &str = "INSERT INTO events (id, owner_id, name, starts_at, venue, capacity, \
     price_cents, status, cancelled_at, created_at, updated_at) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
     ON CONFLICT (id) DO UPDATE \
     SET name = EXCLUDED.name, starts_at = EXCLUDED.starts_at, venue = EXCLUDED.venue, \
         capacity = EXCLUDED.capacity, price_cents = EXCLUDED.price_cents, \
         status = EXCLUDED.status, cancelled_at = EXCLUDED.cancelled_at, \
         updated_at = EXCLUDED.updated_at";

pub struct PgEventRepository {
    pool: PgPool,
}

impl PgEventRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl EventRepository for PgEventRepository {
    async fn find_by_id(&self, id: &EventId) -> Result<Option<Event>, AppError> {
        let row = sqlx::query_as::<_, EventRow>(FIND_BY_ID)
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(Event::try_from).transpose()?)
    }

    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &EventId,
    ) -> Result<Option<Event>, AppError> {
        let row = sqlx::query_as::<_, EventRow>(FIND_BY_ID_FOR_UPDATE)
            .bind(id.as_str())
            .fetch_optional(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(row.map(Event::try_from).transpose()?)
    }

    async fn save(&self, tx: &mut dyn Transaction, event: &Event) -> Result<(), AppError> {
        sqlx::query(UPSERT)
            .bind(event.id().as_str())
            .bind(event.owner_id().as_uuid())
            .bind(event.name().as_str())
            .bind(event.starts_at().instant())
            .bind(event.venue().as_str())
            .bind(event.capacity().value())
            .bind(event.price().cents())
            .bind(event.status().as_str())
            .bind(event.cancelled_at())
            .bind(event.created_at())
            .bind(event.updated_at())
            .execute(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, id: &EventId) -> Result<(), AppError> {
        sqlx::query("DELETE FROM events WHERE id = $1")
            .bind(id.as_str())
            .execute(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(())
    }
}
