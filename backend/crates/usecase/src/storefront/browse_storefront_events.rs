use std::sync::Arc;

use chrono::{DateTime, SecondsFormat, Utc};
use domain::event::StartsAt;
use domain::shared::errors::AppError;
use domain::storefront::{StorefrontEventView, StorefrontQueries};
use serde::Serialize;

/// An event as the storefront shows it. Nothing about capacity, owner or
/// status leaves the public API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontEventOutput {
    pub id: String,
    pub name: String,
    /// RFC 3339 on the product's clock (`-03:00`).
    pub starts_at: String,
    pub venue: String,
    pub price_cents: i64,
    /// Capacity minus the `pending` and `confirmed` tickets, never negative.
    pub available_seats: i64,
}

impl From<StorefrontEventView> for StorefrontEventOutput {
    fn from(view: StorefrontEventView) -> Self {
        Self {
            id: view.id.to_string(),
            name: view.name,
            starts_at: product_time(view.starts_at),
            venue: view.venue,
            price_cents: view.price_cents,
            available_seats: view.occupied.available(view.capacity, view.status),
        }
    }
}

/// Every timestamp leaves the API in RFC 3339 on the product's clock
/// (`-03:00`), to the second.
pub(super) fn product_time(instant: DateTime<Utc>) -> String {
    StartsAt::from_trusted(instant)
        .local()
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// `{"items":[…]}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorefrontEventsOutput {
    pub items: Vec<StorefrontEventOutput>,
}

/// The events on sale with their seats left, soonest first. Public.
pub struct BrowseStorefrontEventsUseCase {
    storefront_queries: Arc<dyn StorefrontQueries>,
}

impl BrowseStorefrontEventsUseCase {
    pub fn new(storefront_queries: Arc<dyn StorefrontQueries>) -> Self {
        Self { storefront_queries }
    }

    pub async fn execute(&self) -> Result<StorefrontEventsOutput, AppError> {
        let views = self.storefront_queries.list_published().await?;
        Ok(StorefrontEventsOutput {
            items: views.into_iter().map(Into::into).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use domain::account::UserId;
    use domain::event::{Capacity, Event, EventDetails, EventName, EventRepository, Price, Venue};
    use domain::shared::unit_of_work::UnitOfWork;
    use domain::ticket::{Buyer, OccupiedSeats, Ticket, TicketRepository, TicketStatus};
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::queries::storefront::in_memory_storefront_queries::InMemoryStorefrontQueries;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    fn draft(name: &str, starts_in_days: i64, capacity: i32) -> Event {
        let details = EventDetails::from_trusted(
            EventName::from_trusted(name.to_owned()),
            StartsAt::from_trusted(Utc::now() + TimeDelta::days(starts_in_days)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(capacity),
            Price::from_trusted(10_000),
        );
        Event::create(UserId::generate(), details, Utc::now())
    }

    fn published(name: &str, starts_in_days: i64, capacity: i32) -> Event {
        let mut event = draft(name, starts_in_days, capacity);
        event.publish(Utc::now()).unwrap();
        event
    }

    fn cancelled(name: &str) -> Event {
        let mut event = published(name, 5, 2);
        event.cancel(Utc::now()).unwrap();
        event
    }

    /// A ticket of `event` in the given status.
    fn ticket(event: &Event, status: TicketStatus) -> Ticket {
        let ticket = Ticket::create(
            event,
            &OccupiedSeats::none(),
            Buyer::Participant(UserId::generate()),
            Utc::now(),
        )
        .unwrap();
        Ticket::restore(
            ticket.id().clone(),
            ticket.code().clone(),
            status,
            ticket.purchase().clone(),
            None,
        )
    }

    async fn use_case(events: &[Event], tickets: &[Ticket]) -> BrowseStorefrontEventsUseCase {
        let event_repo = Arc::new(InMemoryEventRepository::new());
        let ticket_repo = Arc::new(InMemoryTicketRepository::new());
        let mut tx = InMemoryUnitOfWork::new().begin().await.unwrap();
        for event in events {
            event_repo.save(tx.as_mut(), event).await.unwrap();
        }
        for ticket in tickets {
            ticket_repo.save(tx.as_mut(), ticket).await.unwrap();
        }
        tx.commit().await.unwrap();
        BrowseStorefrontEventsUseCase::new(Arc::new(InMemoryStorefrontQueries::new(
            event_repo,
            ticket_repo,
        )))
    }

    #[tokio::test]
    async fn list_storefront_events_orders_by_start_and_computes_available_seats() {
        let later = published("Depois", 20, 2);
        let sooner = published("Antes", 10, 3);
        let tickets = [
            ticket(&sooner, TicketStatus::Pending),
            ticket(&sooner, TicketStatus::Confirmed),
            ticket(&sooner, TicketStatus::Declined),
            ticket(&later, TicketStatus::Pending),
            ticket(&later, TicketStatus::Pending),
        ];
        // The later event is stored first.
        let use_case = use_case(&[later, sooner], &tickets).await;

        let output = use_case.execute().await.unwrap();

        let seen: Vec<(&str, i64)> = output
            .items
            .iter()
            .map(|item| (item.name.as_str(), item.available_seats))
            .collect();
        assert_eq!(seen, [("Antes", 1), ("Depois", 0)]);
        assert!(
            output
                .items
                .iter()
                .all(|item| item.starts_at.ends_with("-03:00"))
        );
        assert_eq!(output.items[0].price_cents, 10_000);
    }

    #[tokio::test]
    async fn list_storefront_events_hides_draft_and_cancelled() {
        let on_sale = published("À venda", 10, 2);
        let use_case = use_case(
            &[draft("Rascunho", 10, 2), cancelled("Cancelado"), on_sale],
            &[],
        )
        .await;

        let output = use_case.execute().await.unwrap();

        let names: Vec<&str> = output.items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["À venda"]);
    }

    #[tokio::test]
    async fn list_storefront_events_is_empty_without_published_events() {
        let output = use_case(&[draft("Rascunho", 10, 2)], &[])
            .await
            .execute()
            .await
            .unwrap();

        assert!(output.items.is_empty());
    }
}
