use async_trait::async_trait;
use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;
use domain::ticket::{OccupiedSeats, Ticket, TicketCode, TicketError, TicketId, TicketRepository};
use sqlx::PgPool;

use super::ticket_row::{COLUMNS, TicketRow};
use crate::persistence::db_error::db_error;
use crate::persistence::pg_unit_of_work::PgTransaction;

/// Only these change after the purchase.
const UPDATE: &str = "UPDATE tickets SET status = $2, checked_in = $3, checked_in_at = $4, \
     updated_at = now() WHERE id = $1";

/// Zero rows inserted means the code belongs to another ticket. Unlike a unique
/// violation, this leaves the transaction usable, so the caller can retry with
/// a new code inside the same transaction.
const INSERT: &str = "INSERT INTO tickets (id, code, event_id, status, channel, buyer_user_id, \
     buyer_email, price_paid_cents, checked_in, checked_in_at, created_at, updated_at) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) \
     ON CONFLICT DO NOTHING";

const OCCUPIED_SEATS: &str = "SELECT count(*) FROM tickets \
     WHERE event_id = $1 AND status IN ('pending', 'confirmed')";

pub struct PgTicketRepository {
    pool: PgPool,
}

impl PgTicketRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TicketRepository for PgTicketRepository {
    async fn find_by_id(&self, id: &TicketId) -> Result<Option<Ticket>, AppError> {
        let row =
            sqlx::query_as::<_, TicketRow>(&format!("SELECT {COLUMNS} FROM tickets WHERE id = $1"))
                .bind(id.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(db_error)?;
        Ok(row.map(Ticket::try_from).transpose()?)
    }

    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &TicketId,
    ) -> Result<Option<Ticket>, AppError> {
        let row = sqlx::query_as::<_, TicketRow>(&format!(
            "SELECT {COLUMNS} FROM tickets WHERE id = $1 FOR UPDATE"
        ))
        .bind(id.as_str())
        .fetch_optional(PgTransaction::connection(tx)?)
        .await
        .map_err(db_error)?;
        Ok(row.map(Ticket::try_from).transpose()?)
    }

    async fn find_by_code_for_update(
        &self,
        tx: &mut dyn Transaction,
        code: &TicketCode,
    ) -> Result<Option<Ticket>, AppError> {
        let row = sqlx::query_as::<_, TicketRow>(&format!(
            "SELECT {COLUMNS} FROM tickets WHERE code = $1 FOR UPDATE"
        ))
        .bind(code.as_str())
        .fetch_optional(PgTransaction::connection(tx)?)
        .await
        .map_err(db_error)?;
        Ok(row.map(Ticket::try_from).transpose()?)
    }

    async fn find_active_for_update(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<Vec<Ticket>, AppError> {
        let rows = sqlx::query_as::<_, TicketRow>(&format!(
            "SELECT {COLUMNS} FROM tickets \
             WHERE event_id = $1 AND status IN ('pending', 'confirmed') ORDER BY id FOR UPDATE"
        ))
        .bind(event_id.as_str())
        .fetch_all(PgTransaction::connection(tx)?)
        .await
        .map_err(db_error)?;
        Ok(rows
            .into_iter()
            .map(Ticket::try_from)
            .collect::<Result<_, TicketError>>()?)
    }

    async fn occupied_seats(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<OccupiedSeats, AppError> {
        let count: i64 = sqlx::query_scalar(OCCUPIED_SEATS)
            .bind(event_id.as_str())
            .fetch_one(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(OccupiedSeats::create(count)?)
    }

    async fn save(&self, tx: &mut dyn Transaction, ticket: &Ticket) -> Result<(), AppError> {
        let connection = PgTransaction::connection(tx)?;
        let updated = sqlx::query(UPDATE)
            .bind(ticket.id().as_str())
            .bind(ticket.status().as_str())
            .bind(ticket.is_checked_in())
            .bind(ticket.checked_in_at())
            .execute(&mut *connection)
            .await
            .map_err(db_error)?;
        if updated.rows_affected() > 0 {
            return Ok(());
        }
        let purchase = ticket.purchase();
        let inserted = sqlx::query(INSERT)
            .bind(ticket.id().as_str())
            .bind(ticket.code().as_str())
            .bind(purchase.event_id().as_str())
            .bind(ticket.status().as_str())
            .bind(purchase.buyer().channel().as_str())
            .bind(purchase.buyer().user_id().map(|id| id.as_uuid()))
            .bind(purchase.buyer().email().map(|email| email.as_str()))
            .bind(purchase.price_paid().cents())
            .bind(ticket.is_checked_in())
            .bind(ticket.checked_in_at())
            .bind(purchase.created_at())
            .execute(connection)
            .await
            .map_err(db_error)?;
        if inserted.rows_affected() == 0 {
            return Err(TicketError::CodeTaken.into());
        }
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, id: &TicketId) -> Result<(), AppError> {
        sqlx::query("DELETE FROM tickets WHERE id = $1")
            .bind(id.as_str())
            .execute(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(())
    }
}
