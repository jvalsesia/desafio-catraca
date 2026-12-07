use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;
use domain::ticket::{PaymentAttempt, PaymentAttemptRepository, TicketId};
use sqlx::PgPool;

use super::payment_attempt_row::{COLUMNS, PaymentAttemptRow};
use crate::persistence::db_error::db_error;
use crate::persistence::pg_unit_of_work::PgTransaction;

/// Only the answer's application changes after the purchase.
const UPSERT: &str = "INSERT INTO payment_attempts (ticket_id, card_last4, decision, due_at, \
     applied_at, outcome, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) \
     ON CONFLICT (ticket_id) DO UPDATE \
     SET applied_at = EXCLUDED.applied_at, outcome = EXCLUDED.outcome";

pub struct PgPaymentAttemptRepository {
    pool: PgPool,
}

impl PgPaymentAttemptRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PaymentAttemptRepository for PgPaymentAttemptRepository {
    async fn find_by_id(&self, ticket_id: &TicketId) -> Result<Option<PaymentAttempt>, AppError> {
        let row = sqlx::query_as::<_, PaymentAttemptRow>(&format!(
            "SELECT {COLUMNS} FROM payment_attempts WHERE ticket_id = $1"
        ))
        .bind(ticket_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?;
        Ok(row.map(PaymentAttempt::try_from).transpose()?)
    }

    async fn claim_next_due(
        &self,
        tx: &mut dyn Transaction,
        now: DateTime<Utc>,
    ) -> Result<Option<PaymentAttempt>, AppError> {
        let row = sqlx::query_as::<_, PaymentAttemptRow>(&format!(
            "SELECT {COLUMNS} FROM payment_attempts \
             WHERE applied_at IS NULL AND due_at <= $1 \
             ORDER BY due_at LIMIT 1 FOR UPDATE SKIP LOCKED"
        ))
        .bind(now)
        .fetch_optional(PgTransaction::connection(tx)?)
        .await
        .map_err(db_error)?;
        Ok(row.map(PaymentAttempt::try_from).transpose()?)
    }

    async fn save(
        &self,
        tx: &mut dyn Transaction,
        attempt: &PaymentAttempt,
    ) -> Result<(), AppError> {
        sqlx::query(UPSERT)
            .bind(attempt.ticket_id().as_str())
            .bind(attempt.card_last4().as_str())
            .bind(attempt.decision().as_str())
            .bind(attempt.due_at())
            .bind(attempt.applied_at())
            .bind(attempt.outcome().map(|outcome| outcome.as_str()))
            .bind(attempt.created_at())
            .execute(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, ticket_id: &TicketId) -> Result<(), AppError> {
        sqlx::query("DELETE FROM payment_attempts WHERE ticket_id = $1")
            .bind(ticket_id.as_str())
            .execute(PgTransaction::connection(tx)?)
            .await
            .map_err(db_error)?;
        Ok(())
    }
}
