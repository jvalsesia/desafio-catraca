use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::payment_attempt_entity::PaymentAttempt;
use super::ticket_entity::TicketId;
use crate::shared::errors::AppError;
use crate::shared::unit_of_work::Transaction;

/// Write-side port for payment attempts.
#[async_trait]
pub trait PaymentAttemptRepository: Send + Sync {
    async fn find_by_id(&self, ticket_id: &TicketId) -> Result<Option<PaymentAttempt>, AppError>;
    /// The unapplied attempt that fell due first, locked until the transaction
    /// ends. Attempts another transaction holds are skipped, so that workers
    /// never wait for each other.
    async fn claim_next_due(
        &self,
        tx: &mut dyn Transaction,
        now: DateTime<Utc>,
    ) -> Result<Option<PaymentAttempt>, AppError>;
    /// Upsert by ticket id.
    async fn save(
        &self,
        tx: &mut dyn Transaction,
        attempt: &PaymentAttempt,
    ) -> Result<(), AppError>;
    /// A missing id is not an error.
    async fn delete(&self, tx: &mut dyn Transaction, ticket_id: &TicketId) -> Result<(), AppError>;
}
