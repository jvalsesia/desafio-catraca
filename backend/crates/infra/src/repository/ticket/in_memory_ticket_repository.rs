use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::Transaction;
use domain::ticket::{OccupiedSeats, Ticket, TicketCode, TicketError, TicketId, TicketRepository};

use crate::persistence::in_memory_unit_of_work::InMemoryTransaction;

#[derive(Default)]
struct Store {
    tickets: HashMap<TicketId, Ticket>,
    /// How many saves of a new ticket still report a taken code.
    forced_collisions: usize,
}

/// Test fake: tickets in a map, which `InMemoryTicketQueries` reads too. Writes
/// take an `InMemoryUnitOfWork` transaction. Like the table, it refuses a code
/// that another ticket holds.
#[derive(Default)]
pub struct InMemoryTicketRepository {
    store: Mutex<Store>,
}

impl InMemoryTicketRepository {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next `n` saves of a new ticket fail with a taken code, to exercise
    /// the retry of the purchase.
    pub fn force_code_taken(&self, n: usize) {
        self.lock().forced_collisions = n;
    }

    pub fn count(&self) -> usize {
        self.lock().tickets.len()
    }

    /// Every stored ticket, in no particular order.
    pub fn all(&self) -> Vec<Ticket> {
        self.lock().tickets.values().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl TicketRepository for InMemoryTicketRepository {
    async fn find_by_id(&self, id: &TicketId) -> Result<Option<Ticket>, AppError> {
        Ok(self.lock().tickets.get(id).cloned())
    }

    async fn find_by_id_for_update(
        &self,
        tx: &mut dyn Transaction,
        id: &TicketId,
    ) -> Result<Option<Ticket>, AppError> {
        InMemoryTransaction::check(tx)?;
        self.find_by_id(id).await
    }

    async fn find_by_code_for_update(
        &self,
        tx: &mut dyn Transaction,
        code: &TicketCode,
    ) -> Result<Option<Ticket>, AppError> {
        InMemoryTransaction::check(tx)?;
        let found = self
            .lock()
            .tickets
            .values()
            .find(|ticket| ticket.code() == code)
            .cloned();
        Ok(found)
    }

    async fn find_active_for_update(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<Vec<Ticket>, AppError> {
        InMemoryTransaction::check(tx)?;
        let mut active: Vec<Ticket> = self
            .lock()
            .tickets
            .values()
            .filter(|ticket| ticket.purchase().event_id() == event_id && ticket.occupies_seat())
            .cloned()
            .collect();
        active.sort_by(|a, b| a.id().as_str().cmp(b.id().as_str()));
        Ok(active)
    }

    async fn occupied_seats(
        &self,
        tx: &mut dyn Transaction,
        event_id: &EventId,
    ) -> Result<OccupiedSeats, AppError> {
        InMemoryTransaction::check(tx)?;
        Ok(occupied_seats_of(&self.all(), event_id)?)
    }

    async fn save(&self, tx: &mut dyn Transaction, ticket: &Ticket) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        let mut store = self.lock();
        if !store.tickets.contains_key(ticket.id()) {
            if store.forced_collisions > 0 {
                store.forced_collisions -= 1;
                return Err(TicketError::CodeTaken.into());
            }
            if store
                .tickets
                .values()
                .any(|other| other.code() == ticket.code())
            {
                return Err(TicketError::CodeTaken.into());
            }
        }
        store.tickets.insert(ticket.id().clone(), ticket.clone());
        Ok(())
    }

    async fn delete(&self, tx: &mut dyn Transaction, id: &TicketId) -> Result<(), AppError> {
        InMemoryTransaction::check(tx)?;
        self.lock().tickets.remove(id);
        Ok(())
    }
}

/// The seats the tickets of one event hold.
pub(crate) fn occupied_seats_of(
    tickets: &[Ticket],
    event_id: &EventId,
) -> Result<OccupiedSeats, TicketError> {
    let held = tickets
        .iter()
        .filter(|ticket| ticket.purchase().event_id() == event_id && ticket.occupies_seat())
        .count();
    OccupiedSeats::create(i64::try_from(held).unwrap_or(i64::MAX))
}
