use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use domain::event::{Event, EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;

use crate::persistence::in_memory_unit_of_work::InMemoryTransaction;

/// Test fake: events in a map, which `InMemoryEventQueries` reads too. Writes
/// take an `InMemoryUnitOfWork` transaction.
#[derive(Default)]
pub struct InMemoryEventRepository {
    events: Mutex<HashMap<EventId, Event>>,
}

impl InMemoryEventRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Every stored event, in no particular order.
    pub fn all(&self) -> Vec<Event> {
        self.lock().values().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<EventId, Event>> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl EventRepository for InMemoryEventRepository {
    async fn find_by_id(&self, id: &EventId) -> Result<Option<Event>, AppError> {
        Ok(self.lock().get(id).cloned())
    }

    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &EventId,
    ) -> Result<Option<Event>, AppError> {
        InMemoryTransaction::check(tx)?;
        self.find_by_id(id).await
    }

    async fn save(&self, tx: &mut dyn Transaction, event: &Event) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        self.lock().insert(event.id().clone(), event.clone());
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, id: &EventId) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        self.lock().remove(id);
        Ok(())
    }
}
