use async_trait::async_trait;

use super::occupied_seats_vo::OccupiedSeats;
use super::ticket_code_vo::TicketCode;
use super::ticket_entity::{Ticket, TicketId};
use crate::event::EventId;
use crate::shared::errors::AppError;
use crate::shared::unit_of_work::Transaction;

/// Write-side port for tickets.
///
/// Every write happens inside a transaction of the
/// [`UnitOfWork`](crate::shared::unit_of_work::UnitOfWork), after the event of
/// the ticket was locked. Reads that precede a mutation lock the rows they
/// return.
#[async_trait]
pub trait TicketRepository: Send + Sync {
    async fn find_by_id(&self, id: &TicketId) -> Result<Option<Ticket>, AppError>;
    /// Reads the ticket and locks it until the transaction ends.
    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &TicketId,
    ) -> Result<Option<Ticket>, AppError>;
    /// Reads the ticket with this code and locks it until the transaction ends.
    async fn find_by_code_for_update(
        &self,
        tx: &mut dyn Transaction,
        code: &TicketCode,
    ) -> Result<Option<Ticket>, AppError>;
    /// The `pending` and `confirmed` tickets of an event, locked, in id order.
    async fn find_active_for_update(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<Vec<Ticket>, AppError>;
    /// Seats held by `pending` and `confirmed` tickets of the event.
    async fn occupied_seats(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<OccupiedSeats, AppError>;
    /// Upsert by id. Saving a new ticket whose code belongs to another ticket
    /// fails with [`TicketError::CodeTaken`](super::TicketError::CodeTaken)
    /// and leaves the transaction usable.
    async fn save(&self, tx: &mut dyn Transaction, ticket: &Ticket) -> Result<(), AppError>;
    /// A missing id is not an error.
    async fn delete(&self, tx: &mut dyn Transaction, id: &TicketId) -> Result<(), AppError>;
}
