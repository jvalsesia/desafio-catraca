use std::sync::Arc;

use async_trait::async_trait;
use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::ticket::{OccupiedSeats, Ticket, TicketId, TicketQueries, TicketView};

use crate::repository::ticket::in_memory_ticket_repository::{
    InMemoryTicketRepository, occupied_seats_of,
};

/// Test fake: reads what the repository fake holds.
pub struct InMemoryTicketQueries {
    tickets: Arc<InMemoryTicketRepository>,
}

impl InMemoryTicketQueries {
    pub fn new(tickets: Arc<InMemoryTicketRepository>) -> Self {
        Self { tickets }
    }
}

fn view_of(ticket: &Ticket) -> TicketView {
    let purchase = ticket.purchase();
    TicketView {
        id: ticket.id().clone(),
        code: ticket.code().clone(),
        event_id: purchase.event_id().clone(),
        status: ticket.status(),
        checked_in: ticket.is_checked_in(),
        checked_in_at: ticket.checked_in_at(),
        price_paid_cents: purchase.price_paid().cents(),
        channel: purchase.buyer().channel(),
        buyer_user_id: purchase.buyer().user_id(),
        buyer_email: purchase
            .buyer()
            .email()
            .map(|email| email.as_str().to_owned()),
        created_at: purchase.created_at(),
    }
}

#[async_trait]
impl TicketQueries for InMemoryTicketQueries {
    async fn occupied_seats(&self, event_id: &EventId) -> Result<OccupiedSeats, AppError> {
        Ok(occupied_seats_of(&self.tickets.all(), event_id)?)
    }

    async fn find_by_id(&self, id: &TicketId) -> Result<Option<TicketView>, AppError> {
        Ok(self
            .tickets
            .all()
            .iter()
            .find(|ticket| ticket.id() == id)
            .map(view_of))
    }
}
