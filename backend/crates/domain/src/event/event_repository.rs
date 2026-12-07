use async_trait::async_trait;

use super::event_entity::{Event, EventId};
use crate::shared::errors::AppError;
use crate::shared::unit_of_work::Transaction;

/// Write-side port for events.
///
/// Every write happens inside a transaction of the
/// [`UnitOfWork`](crate::shared::unit_of_work::UnitOfWork). A mutation of an
/// existing event first locks it with
/// [`find_by_id_for_update`](Self::find_by_id_for_update).
#[async_trait]
pub trait EventRepository: Send + Sync {
    async fn find_by_id(&self, id: &EventId) -> Result<Option<Event>, AppError>;
    /// Reads the event and locks it until the transaction ends, so that the
    /// mutations of one event happen one at a time.
    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &EventId,
    ) -> Result<Option<Event>, AppError>;
    /// Upsert by id.
    async fn save(&self, tx: &mut dyn Transaction, event: &Event) -> Result<(), AppError>;
    /// A missing id is not an error.
    async fn delete(&self, tx: &mut dyn Transaction, id: &EventId) -> Result<(), AppError>;
}
