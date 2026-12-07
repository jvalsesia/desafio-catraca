use std::sync::Arc;

use chrono::SecondsFormat;
use domain::account::Actor;
use domain::event::{EventQueries, EventSummary, StartsAt};
use domain::shared::errors::AppError;
use domain::shared::pagination::{PageInput, PageOutput};
use serde::Serialize;

/// An event as the organizer's list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSummaryOutput {
    pub id: String,
    pub name: String,
    /// RFC 3339 on the product's clock (`-03:00`).
    pub starts_at: String,
    pub venue: String,
    pub status: &'static str,
}

impl From<EventSummary> for EventSummaryOutput {
    fn from(summary: EventSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            name: summary.name,
            starts_at: StartsAt::from_trusted(summary.starts_at)
                .local()
                .to_rfc3339_opts(SecondsFormat::Secs, false),
            venue: summary.venue,
            status: summary.status.as_str(),
        }
    }
}

pub struct ListOwnedEventsInput {
    pub actor: Actor,
    pub page: PageInput,
}

/// The actor's events, soonest first.
pub struct ListOwnedEventsUseCase {
    event_queries: Arc<dyn EventQueries>,
}

impl ListOwnedEventsUseCase {
    pub fn new(event_queries: Arc<dyn EventQueries>) -> Self {
        Self { event_queries }
    }

    pub async fn execute(
        &self,
        input: ListOwnedEventsInput,
    ) -> Result<PageOutput<EventSummaryOutput>, AppError> {
        input.actor.require_organizer()?;
        let page = self
            .event_queries
            .list_owned(input.actor.user_id(), &input.page)
            .await?;
        Ok(PageOutput {
            items: page.items.into_iter().map(Into::into).collect(),
            page: page.page,
            page_size: page.page_size,
            total: page.total,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use domain::account::{Role, UserId};
    use domain::event::{Capacity, Event, EventDetails, EventName, EventRepository, Price, Venue};
    use domain::shared::unit_of_work::UnitOfWork;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::queries::event::in_memory_event_queries::InMemoryEventQueries;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;

    use super::*;

    fn event(owner: UserId, name: &str, starts_in_days: i64) -> Event {
        let details = EventDetails::from_trusted(
            EventName::from_trusted(name.to_owned()),
            StartsAt::from_trusted(Utc::now() + TimeDelta::days(starts_in_days)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(2),
            Price::from_trusted(10_000),
        );
        Event::create(owner, details, Utc::now())
    }

    #[tokio::test]
    async fn list_owned_events_only_lists_the_actor_sorted() {
        let events = Arc::new(InMemoryEventRepository::new());
        let (a, b) = (UserId::generate(), UserId::generate());
        let mut tx = InMemoryUnitOfWork::new().begin().await.unwrap();
        for event in [
            event(a, "Terceiro", 30),
            event(a, "Primeiro", 10),
            event(b, "De B", 1),
            event(a, "Segundo", 20),
        ] {
            events.save(tx.as_mut(), &event).await.unwrap();
        }
        tx.commit().await.unwrap();
        let use_case = ListOwnedEventsUseCase::new(Arc::new(InMemoryEventQueries::new(events)));

        let page = use_case
            .execute(ListOwnedEventsInput {
                actor: Actor::create(a, Role::Organizer),
                page: PageInput::new(None, None),
            })
            .await
            .unwrap();

        let names: Vec<&str> = page.items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["Primeiro", "Segundo", "Terceiro"]);
        assert_eq!((page.total, page.page, page.page_size), (3, 1, 50));
    }

    #[tokio::test]
    async fn list_owned_events_rejects_participants() {
        let events = Arc::new(InMemoryEventRepository::new());
        let use_case = ListOwnedEventsUseCase::new(Arc::new(InMemoryEventQueries::new(events)));

        let err = use_case
            .execute(ListOwnedEventsInput {
                actor: Actor::create(UserId::generate(), Role::Participant),
                page: PageInput::new(None, None),
            })
            .await
            .unwrap_err();

        assert_eq!(err.code(), "forbidden");
    }
}
