use std::sync::Arc;

use domain::account::{Actor, ClockGateway};
use domain::event::{EventError, EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::TicketRepository;

use super::get_owned_event::OwnedEventOutput;

pub struct PublishEventInput {
    pub actor: Actor,
    /// As it came in the path.
    pub event_id: String,
}

/// Puts one of the actor's drafts on sale, under its lock, and shows its seats.
pub struct PublishEventUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    ticket_repo: Arc<dyn TicketRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl PublishEventUseCase {
    pub fn new(
        unit_of_work: Arc<dyn UnitOfWork>,
        event_repo: Arc<dyn EventRepository>,
        ticket_repo: Arc<dyn TicketRepository>,
        clock: Arc<dyn ClockGateway>,
    ) -> Self {
        Self {
            unit_of_work,
            event_repo,
            ticket_repo,
            clock,
        }
    }

    pub async fn execute(&self, input: PublishEventInput) -> Result<OwnedEventOutput, AppError> {
        input.actor.require_organizer()?;
        let id = EventId::parse(&input.event_id).map_err(|_| EventError::NotFound)?;

        let mut tx = self.unit_of_work.begin().await?;
        let mut event = self
            .event_repo
            .find_by_id_for_update(tx.as_mut(), &id)
            .await?
            .filter(|event| event.is_owned_by(input.actor.user_id()))
            .ok_or(EventError::NotFound)?;
        event.publish(self.clock.now())?;
        self.event_repo.save(tx.as_mut(), &event).await?;
        let occupied = self
            .ticket_repo
            .occupied_seats(tx.as_mut(), event.id())
            .await?;
        tx.commit().await?;

        Ok(OwnedEventOutput {
            event: (&event, occupied).into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use domain::account::{Role, UserId};
    use domain::event::{
        Capacity, Event, EventDetails, EventName, EventStatus, Price, StartsAt, Venue,
    };
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    #[tokio::test]
    async fn publish_event_moves_a_draft_to_published() {
        let events = Arc::new(InMemoryEventRepository::new());
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let owner = UserId::generate();
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(Utc::now()),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(2),
            Price::from_trusted(10_000),
        );
        let event = Event::create(owner, details, Utc::now());
        let mut tx = uow.begin().await.unwrap();
        events.save(tx.as_mut(), &event).await.unwrap();
        tx.commit().await.unwrap();
        let use_case = PublishEventUseCase::new(
            uow,
            events.clone(),
            Arc::new(InMemoryTicketRepository::new()),
            Arc::new(FixedClockGateway::starting_now()),
        );

        let output = use_case
            .execute(PublishEventInput {
                actor: Actor::create(owner, Role::Organizer),
                event_id: event.id().to_string(),
            })
            .await
            .unwrap()
            .event;

        assert_eq!(output.status, "published");
        assert_eq!((output.occupied_seats, output.available_seats), (0, 2));
        let saved = events.find_by_id(event.id()).await.unwrap().unwrap();
        assert_eq!(saved.status(), EventStatus::Published);
    }
}
