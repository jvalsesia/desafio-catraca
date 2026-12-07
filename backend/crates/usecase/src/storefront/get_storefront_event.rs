use std::sync::Arc;

use domain::event::EventId;
use domain::shared::errors::AppError;
use domain::storefront::StorefrontQueries;
use domain::ticket::TicketError;
use serde::Serialize;

use super::browse_storefront_events::StorefrontEventOutput;

pub struct GetStorefrontEventInput {
    /// As it came in the path.
    pub event_id: String,
}

/// `{"event":{…}}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontEventDetailOutput {
    pub event: StorefrontEventOutput,
}

/// One event on sale. A draft, a cancelled, an unknown and a malformed id are
/// all the same answer: not available. Public.
pub struct GetStorefrontEventUseCase {
    storefront_queries: Arc<dyn StorefrontQueries>,
}

impl GetStorefrontEventUseCase {
    pub fn new(storefront_queries: Arc<dyn StorefrontQueries>) -> Self {
        Self { storefront_queries }
    }

    pub async fn execute(
        &self,
        input: GetStorefrontEventInput,
    ) -> Result<StorefrontEventDetailOutput, AppError> {
        let id = EventId::parse(&input.event_id).map_err(|_| TicketError::EventNotAvailable)?;
        let view = self
            .storefront_queries
            .find_published(&id)
            .await?
            .ok_or(TicketError::EventNotAvailable)?;
        Ok(StorefrontEventDetailOutput { event: view.into() })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use domain::account::UserId;
    use domain::event::{
        Capacity, Event, EventDetails, EventName, EventRepository, Price, StartsAt, Venue,
    };
    use domain::shared::unit_of_work::UnitOfWork;
    use domain::ticket::{Buyer, OccupiedSeats, Ticket, TicketRepository};
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::queries::storefront::in_memory_storefront_queries::InMemoryStorefrontQueries;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    fn draft() -> Event {
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(Utc::now() + TimeDelta::days(10)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(2),
            Price::from_trusted(10_000),
        );
        Event::create(UserId::generate(), details, Utc::now())
    }

    fn input(event_id: &str) -> GetStorefrontEventInput {
        GetStorefrontEventInput {
            event_id: event_id.to_owned(),
        }
    }

    #[tokio::test]
    async fn get_storefront_event_is_not_available_unless_published() {
        let events = Arc::new(InMemoryEventRepository::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
        let unpublished = draft();
        let mut cancelled = draft();
        cancelled.publish(Utc::now()).unwrap();
        cancelled.cancel(Utc::now()).unwrap();
        let mut on_sale = draft();
        on_sale.publish(Utc::now()).unwrap();
        let held = Ticket::create(
            &on_sale,
            &OccupiedSeats::none(),
            Buyer::Participant(UserId::generate()),
            Utc::now(),
        )
        .unwrap();
        let mut tx = InMemoryUnitOfWork::new().begin().await.unwrap();
        for event in [&unpublished, &cancelled, &on_sale] {
            events.save(tx.as_mut(), event).await.unwrap();
        }
        tickets.save(tx.as_mut(), &held).await.unwrap();
        tx.commit().await.unwrap();
        let use_case = GetStorefrontEventUseCase::new(Arc::new(InMemoryStorefrontQueries::new(
            events, tickets,
        )));

        for id in [
            unpublished.id().as_str(),
            cancelled.id().as_str(),
            "evt_zzzzzzzzzz",
            "not-an-id",
        ] {
            let err = use_case.execute(input(id)).await.unwrap_err();
            assert_eq!(err.code(), "event_not_available", "{id}");
        }

        let event = use_case
            .execute(input(on_sale.id().as_str()))
            .await
            .unwrap()
            .event;
        assert_eq!(event.id, on_sale.id().as_str());
        assert_eq!(event.name, "Show");
        assert_eq!(event.available_seats, 1);
    }
}
