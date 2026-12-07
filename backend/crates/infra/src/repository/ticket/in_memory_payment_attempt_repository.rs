use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;
use domain::ticket::{PaymentAttempt, PaymentAttemptRepository, TicketId};

use crate::persistence::in_memory_unit_of_work::InMemoryTransaction;

/// Test fake: attempts in a map, keyed by ticket id. Writes take an
/// `InMemoryUnitOfWork` transaction, which already serializes them.
#[derive(Default)]
pub struct InMemoryPaymentAttemptRepository {
    attempts: Mutex<HashMap<TicketId, PaymentAttempt>>,
}

impl InMemoryPaymentAttemptRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Every stored attempt, in no particular order.
    pub fn all(&self) -> Vec<PaymentAttempt> {
        self.lock().values().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<TicketId, PaymentAttempt>> {
        self.attempts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl PaymentAttemptRepository for InMemoryPaymentAttemptRepository {
    async fn find_by_id(&self, ticket_id: &TicketId) -> Result<Option<PaymentAttempt>, AppError> {
        Ok(self.lock().get(ticket_id).cloned())
    }

    async fn claim_next_due(
        &self,
        tx: &mut dyn Transaction,
        now: DateTime<Utc>,
    ) -> Result<Option<PaymentAttempt>, AppError> {
        InMemoryTransaction::check(tx)?;
        let next = self
            .lock()
            .values()
            .filter(|attempt| !attempt.is_applied() && attempt.due_at() <= now)
            .min_by_key(|attempt| attempt.due_at())
            .cloned();
        Ok(next)
    }

    async fn save(
        &self,
        tx: &mut dyn Transaction,
        attempt: &PaymentAttempt,
    ) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        self.lock()
            .insert(attempt.ticket_id().clone(), attempt.clone());
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, ticket_id: &TicketId) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        self.lock().remove(ticket_id);
        Ok(())
    }
}
