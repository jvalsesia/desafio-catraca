use std::sync::Arc;

use async_trait::async_trait;
use domain::account::UserId;
use domain::event::{Event, EventId};
use domain::shared::errors::AppError;
use domain::storefront::{StorefrontEventView, StorefrontQueries, StorefrontTicketView};
use domain::ticket::SalesChannel;

use crate::repository::event::in_memory_event_repository::InMemoryEventRepository;
use crate::repository::ticket::in_memory_ticket_repository::{
    InMemoryTicketRepository, occupied_seats_of,
};

/// Test fake: applies the filters and the order of the SQL to what the event
/// and ticket fakes hold.
pub struct InMemoryStorefrontQueries {
    events: Arc<InMemoryEventRepository>,
    tickets: Arc<InMemoryTicketRepository>,
}

impl InMemoryStorefrontQueries {
    pub fn new(
        events: Arc<InMemoryEventRepository>,
        tickets: Arc<InMemoryTicketRepository>,
    ) -> Self {
        Self { events, tickets }
    }

    fn view_of(&self, event: &Event) -> Result<StorefrontEventView, AppError> {
        Ok(StorefrontEventView {
            id: event.id().clone(),
            name: event.name().as_str().to_owned(),
            starts_at: event.starts_at().instant(),
            venue: event.venue().as_str().to_owned(),
            price_cents: event.price().cents(),
            capacity: event.capacity(),
            status: event.status(),
            occupied: occupied_seats_of(&self.tickets.all(), event.id())?,
        })
    }
}

#[async_trait]
impl StorefrontQueries for InMemoryStorefrontQueries {
    async fn list_published(&self) -> Result<Vec<StorefrontEventView>, AppError> {
        let mut published: Vec<Event> = self
            .events
            .all()
            .into_iter()
            .filter(Event::is_published)
            .collect();
        published.sort_by(|a, b| {
            (a.starts_at().instant(), a.created_at(), a.id().as_str()).cmp(&(
                b.starts_at().instant(),
                b.created_at(),
                b.id().as_str(),
            ))
        });
        published.iter().map(|event| self.view_of(event)).collect()
    }

    async fn find_published(&self, id: &EventId) -> Result<Option<StorefrontEventView>, AppError> {
        self.events
            .all()
            .iter()
            .find(|event| event.id() == id && event.is_published())
            .map(|event| self.view_of(event))
            .transpose()
    }

    async fn list_tickets_of(
        &self,
        buyer_id: UserId,
    ) -> Result<Vec<StorefrontTicketView>, AppError> {
        let events = self.events.all();
        let mut tickets: Vec<_> = self
            .tickets
            .all()
            .into_iter()
            .filter(|ticket| {
                let buyer = ticket.purchase().buyer();
                buyer.channel() == SalesChannel::Storefront && buyer.user_id() == Some(buyer_id)
            })
            .collect();
        tickets.sort_by(|a, b| {
            (b.purchase().created_at(), b.id().as_str())
                .cmp(&(a.purchase().created_at(), a.id().as_str()))
        });
        let mut views = Vec::with_capacity(tickets.len());
        for ticket in &tickets {
            // The table joins on a foreign key: a ticket without its event
            // cannot exist, so it is skipped rather than invented.
            if let Some(event) = events
                .iter()
                .find(|event| event.id() == ticket.purchase().event_id())
            {
                views.push(StorefrontTicketView {
                    id: ticket.id().clone(),
                    code: ticket.code().clone(),
                    status: ticket.status(),
                    created_at: ticket.purchase().created_at(),
                    event_id: event.id().clone(),
                    event_name: event.name().as_str().to_owned(),
                    event_starts_at: event.starts_at().instant(),
                    event_venue: event.venue().as_str().to_owned(),
                });
            }
        }
        Ok(views)
    }
}
