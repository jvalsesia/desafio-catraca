use std::sync::Arc;

use domain::account::{Actor, ClockGateway};
use domain::event::{EventError, EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;

use super::get_owned_event::OwnedEventOutput;

pub struct CancelEventInput {
    pub actor: Actor,
    /// As it came in the path.
    pub event_id: String,
}

/// Cancels one of the actor's published events, for good, under its lock.
pub struct CancelEventUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl CancelEventUseCase {
    pub fn new(
        unit_of_work: Arc<dyn UnitOfWork>,
        event_repo: Arc<dyn EventRepository>,
        clock: Arc<dyn ClockGateway>,
    ) -> Self {
        Self {
            unit_of_work,
            event_repo,
            clock,
        }
    }

    pub async fn execute(&self, input: CancelEventInput) -> Result<OwnedEventOutput, AppError> {
        input.actor.require_organizer()?;
        let id = EventId::parse(&input.event_id).map_err(|_| EventError::NotFound)?;

        let mut tx = self.unit_of_work.begin().await?;
        let mut event = self
            .event_repo
            .find_by_id_for_update(tx.as_mut(), &id)
            .await?
            .filter(|event| event.is_owned_by(input.actor.user_id()))
            .ok_or(EventError::NotFound)?;
        event.cancel(self.clock.now())?;
        self.event_repo.save(tx.as_mut(), &event).await?;
        // The tickets of the event are settled here, in this transaction,
        // before committing (ticketing).
        tx.commit().await?;

        Ok(OwnedEventOutput {
            event: (&event).into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use domain::account::{Role, UserId};
    use domain::event::{Capacity, Event, EventDetails, EventName, Price, StartsAt, Venue};
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;

    use super::super::publish_event::{PublishEventInput, PublishEventUseCase};
    use super::*;

    struct Fixture {
        publish: PublishEventUseCase,
        cancel: CancelEventUseCase,
        owner: UserId,
        event_id: String,
    }

    /// Both transitions over one stored draft.
    async fn fixture() -> Fixture {
        let events = Arc::new(InMemoryEventRepository::new());
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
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
        Fixture {
            publish: PublishEventUseCase::new(uow.clone(), events.clone(), clock.clone()),
            cancel: CancelEventUseCase::new(uow, events, clock),
            owner,
            event_id: event.id().to_string(),
        }
    }

    impl Fixture {
        async fn publish(&self, user_id: UserId, role: Role) -> Result<&'static str, &'static str> {
            let input = PublishEventInput {
                actor: Actor::create(user_id, role),
                event_id: self.event_id.clone(),
            };
            let result = self.publish.execute(input).await;
            result
                .map(|output| output.event.status)
                .map_err(|err| err.code())
        }

        async fn cancel(&self, user_id: UserId, role: Role) -> Result<&'static str, &'static str> {
            let input = CancelEventInput {
                actor: Actor::create(user_id, role),
                event_id: self.event_id.clone(),
            };
            let result = self.cancel.execute(input).await;
            result
                .map(|output| output.event.status)
                .map_err(|err| err.code())
        }
    }

    #[tokio::test]
    async fn publish_and_cancel_order_of_errors() {
        let f = fixture().await;
        let owner = f.owner;
        let stranger = UserId::generate();
        let organizer = Role::Organizer;

        // Role first, then ownership, then the status.
        assert_eq!(f.cancel(owner, Role::Participant).await, Err("forbidden"));
        assert_eq!(f.cancel(stranger, organizer).await, Err("event_not_found"));
        assert_eq!(f.cancel(owner, organizer).await, Err("event_not_published"));
        assert_eq!(f.publish(owner, Role::Participant).await, Err("forbidden"));
        assert_eq!(f.publish(stranger, organizer).await, Err("event_not_found"));

        assert_eq!(f.publish(owner, organizer).await, Ok("published"));
        assert_eq!(
            f.publish(owner, organizer).await,
            Err("event_already_published")
        );
        assert_eq!(f.cancel(owner, organizer).await, Ok("cancelled"));
        assert_eq!(f.cancel(owner, organizer).await, Err("event_cancelled"));
        assert_eq!(f.publish(owner, organizer).await, Err("event_cancelled"));
        assert_eq!(f.cancel(stranger, organizer).await, Err("event_not_found"));
    }
}
