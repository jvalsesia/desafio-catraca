use std::sync::Arc;

use chrono::{DateTime, SecondsFormat, Utc};
use domain::account::Actor;
use domain::event::{Event, EventError, EventId, EventQueries, EventView, StartsAt};
use domain::shared::errors::AppError;
use serde::Serialize;

/// An event as the API shows it to its organizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventOutput {
    pub id: String,
    pub name: String,
    pub starts_at: String,
    pub venue: String,
    pub capacity: i32,
    pub price_cents: i64,
    pub status: &'static str,
    pub created_at: String,
    pub cancelled_at: Option<String>,
}

impl From<&Event> for EventOutput {
    fn from(event: &Event) -> Self {
        Self {
            id: event.id().to_string(),
            name: event.name().as_str().to_owned(),
            starts_at: product_time(event.starts_at().instant()),
            venue: event.venue().as_str().to_owned(),
            capacity: event.capacity().value(),
            price_cents: event.price().cents(),
            status: event.status().as_str(),
            created_at: product_time(event.created_at()),
            cancelled_at: event.cancelled_at().map(product_time),
        }
    }
}

impl From<EventView> for EventOutput {
    fn from(view: EventView) -> Self {
        Self {
            id: view.id.to_string(),
            name: view.name,
            starts_at: product_time(view.starts_at),
            venue: view.venue,
            capacity: view.capacity,
            price_cents: view.price_cents,
            status: view.status.as_str(),
            created_at: product_time(view.created_at),
            cancelled_at: view.cancelled_at.map(product_time),
        }
    }
}

/// `{"event":{…}}`: the answer of every operation on a single event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnedEventOutput {
    pub event: EventOutput,
}

/// Every timestamp leaves the API in RFC 3339 on the product's clock
/// (`-03:00`), to the second.
fn product_time(instant: DateTime<Utc>) -> String {
    StartsAt::from_trusted(instant)
        .local()
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

pub struct GetOwnedEventInput {
    pub actor: Actor,
    /// As it came in the path.
    pub event_id: String,
}

/// One of the actor's events. Another organizer's event is not found.
pub struct GetOwnedEventUseCase {
    event_queries: Arc<dyn EventQueries>,
}

impl GetOwnedEventUseCase {
    pub fn new(event_queries: Arc<dyn EventQueries>) -> Self {
        Self { event_queries }
    }

    pub async fn execute(&self, input: GetOwnedEventInput) -> Result<OwnedEventOutput, AppError> {
        input.actor.require_organizer()?;
        let id = EventId::parse(&input.event_id).map_err(|_| EventError::NotFound)?;
        let view = self
            .event_queries
            .find_by_id(&id)
            .await?
            .filter(|view| view.owner_id == input.actor.user_id())
            .ok_or(EventError::NotFound)?;
        Ok(OwnedEventOutput { event: view.into() })
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{Role, UserId};
    use domain::event::{
        Capacity, EventDetails, EventName, EventRepository, Price, StartsAt, Venue,
    };
    use domain::shared::unit_of_work::UnitOfWork;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::queries::event::in_memory_event_queries::InMemoryEventQueries;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;

    use super::*;

    fn instant(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw).unwrap().to_utc()
    }

    /// A use case over one stored event of `owner`.
    async fn fixture(owner: UserId) -> (GetOwnedEventUseCase, EventId) {
        let events = Arc::new(InMemoryEventRepository::new());
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(instant("2030-12-06T00:00:00Z")),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(2),
            Price::from_trusted(10_000),
        );
        let event = Event::create(owner, details, instant("2026-12-03T18:04:05.123456Z"));
        let mut tx = InMemoryUnitOfWork::new().begin().await.unwrap();
        events.save(tx.as_mut(), &event).await.unwrap();
        tx.commit().await.unwrap();
        let queries = Arc::new(InMemoryEventQueries::new(events));
        (GetOwnedEventUseCase::new(queries), event.id().clone())
    }

    fn input(user_id: UserId, role: Role, event_id: &str) -> GetOwnedEventInput {
        GetOwnedEventInput {
            actor: Actor::create(user_id, role),
            event_id: event_id.to_owned(),
        }
    }

    #[tokio::test]
    async fn get_owned_event_shows_times_on_the_product_clock() {
        let owner = UserId::generate();
        let (use_case, id) = fixture(owner).await;

        let event = use_case
            .execute(input(owner, Role::Organizer, id.as_str()))
            .await
            .unwrap()
            .event;

        assert_eq!(event.id, id.as_str());
        assert_eq!(event.starts_at, "2030-12-05T21:00:00-03:00");
        assert_eq!(event.created_at, "2026-12-03T15:04:05-03:00");
        assert_eq!(event.cancelled_at, None);
        assert_eq!(event.status, "draft");
        assert_eq!(event.price_cents, 10_000);
    }

    #[tokio::test]
    async fn get_owned_event_hides_other_organizers_events() {
        let (use_case, id) = fixture(UserId::generate()).await;

        let err = use_case
            .execute(input(UserId::generate(), Role::Organizer, id.as_str()))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "event_not_found");
    }

    #[tokio::test]
    async fn get_owned_event_rejects_participants() {
        let owner = UserId::generate();
        let (use_case, id) = fixture(owner).await;

        let err = use_case
            .execute(input(owner, Role::Participant, id.as_str()))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "forbidden");
    }

    #[tokio::test]
    async fn get_owned_event_malformed_id_is_not_found() {
        let owner = UserId::generate();
        let (use_case, _) = fixture(owner).await;

        for id in ["abc", "evt_zzzzzzzzzz"] {
            let err = use_case
                .execute(input(owner, Role::Organizer, id))
                .await
                .unwrap_err();

            assert_eq!(err.code(), "event_not_found", "{id}");
        }
    }
}
