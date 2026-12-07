use std::sync::Arc;

use domain::account::Actor;
use domain::shared::errors::AppError;
use domain::storefront::{StorefrontQueries, StorefrontTicketView};
use serde::Serialize;

use super::browse_storefront_events::product_time;

pub struct GetMyTicketsInput {
    pub actor: Actor,
}

/// The event a ticket belongs to, as "Meus ingressos" shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyTicketEventOutput {
    pub id: String,
    pub name: String,
    pub starts_at: String,
    pub venue: String,
}

/// A ticket as "Meus ingressos" shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyTicketOutput {
    pub id: String,
    pub code: String,
    /// The API value (`pending`, `confirmed`, `declined`, `cancelled`,
    /// `refunded`); the page maps it to its label.
    pub status: &'static str,
    pub created_at: String,
    pub event: MyTicketEventOutput,
}

impl From<StorefrontTicketView> for MyTicketOutput {
    fn from(view: StorefrontTicketView) -> Self {
        Self {
            id: view.id.to_string(),
            code: view.code.as_str().to_owned(),
            status: view.status.as_str(),
            created_at: product_time(view.created_at),
            event: MyTicketEventOutput {
                id: view.event_id.to_string(),
                name: view.event_name,
                starts_at: product_time(view.event_starts_at),
                venue: view.event_venue,
            },
        }
    }
}

/// `{"items":[…]}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MyTicketsOutput {
    pub items: Vec<MyTicketOutput>,
}

/// The participant's own storefront tickets, newest first (R09).
pub struct GetMyTicketsUseCase {
    storefront_queries: Arc<dyn StorefrontQueries>,
}

impl GetMyTicketsUseCase {
    pub fn new(storefront_queries: Arc<dyn StorefrontQueries>) -> Self {
        Self { storefront_queries }
    }

    pub async fn execute(&self, input: GetMyTicketsInput) -> Result<MyTicketsOutput, AppError> {
        input.actor.require_participant()?;
        let views = self
            .storefront_queries
            .list_tickets_of(input.actor.user_id())
            .await?;
        Ok(MyTicketsOutput {
            items: views.into_iter().map(Into::into).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta, Utc};
    use domain::account::{Email, Role, UserId};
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

    fn on_sale() -> Event {
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(Utc::now() + TimeDelta::days(10)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(10),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(UserId::generate(), details, Utc::now());
        event.publish(Utc::now()).unwrap();
        event
    }

    fn ticket(event: &Event, buyer: Buyer, created_at: DateTime<Utc>) -> Ticket {
        Ticket::create(event, &OccupiedSeats::none(), buyer, created_at).unwrap()
    }

    fn actor(user_id: UserId, role: Role) -> GetMyTicketsInput {
        GetMyTicketsInput {
            actor: Actor::create(user_id, role),
        }
    }

    async fn use_case(event: &Event, tickets: &[Ticket]) -> GetMyTicketsUseCase {
        let events = Arc::new(InMemoryEventRepository::new());
        let ticket_repo = Arc::new(InMemoryTicketRepository::new());
        let mut tx = InMemoryUnitOfWork::new().begin().await.unwrap();
        events.save(tx.as_mut(), event).await.unwrap();
        for ticket in tickets {
            ticket_repo.save(tx.as_mut(), ticket).await.unwrap();
        }
        tx.commit().await.unwrap();
        GetMyTicketsUseCase::new(Arc::new(InMemoryStorefrontQueries::new(
            events,
            ticket_repo,
        )))
    }

    #[tokio::test]
    async fn list_my_tickets_requires_a_participant() {
        let event = on_sale();
        let use_case = use_case(&event, &[]).await;

        let err = use_case
            .execute(actor(UserId::generate(), Role::Organizer))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "forbidden");
    }

    #[tokio::test]
    async fn list_my_tickets_lists_only_own_storefront_tickets_newest_first() {
        let event = on_sale();
        let (me, other) = (UserId::generate(), UserId::generate());
        let now = Utc::now();
        let oldest = ticket(&event, Buyer::Participant(me), now - TimeDelta::minutes(10));
        let middle = ticket(&event, Buyer::Participant(me), now - TimeDelta::minutes(5));
        let newest = ticket(&event, Buyer::Participant(me), now - TimeDelta::minutes(1));
        let others = ticket(&event, Buyer::Participant(other), now);
        let partner = ticket(
            &event,
            Buyer::Partner(Email::create("ana@example.com").unwrap()),
            now,
        );
        let use_case = use_case(
            &event,
            &[
                oldest.clone(),
                newest.clone(),
                others,
                partner,
                middle.clone(),
            ],
        )
        .await;

        let output = use_case
            .execute(actor(me, Role::Participant))
            .await
            .unwrap();

        let codes: Vec<&str> = output.items.iter().map(|item| item.code.as_str()).collect();
        assert_eq!(
            codes,
            [
                newest.code().as_str(),
                middle.code().as_str(),
                oldest.code().as_str()
            ]
        );
        let first = &output.items[0];
        assert_eq!(first.status, "pending");
        assert_eq!(first.event.id, event.id().as_str());
        assert_eq!(first.event.name, "Show");
        assert_eq!(first.event.venue, "Bar do Centro");
        assert!(first.created_at.ends_with("-03:00"));
        assert!(first.event.starts_at.ends_with("-03:00"));
    }
}
