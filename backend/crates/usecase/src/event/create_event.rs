use std::sync::Arc;

use domain::account::{Actor, ClockGateway};
use domain::event::{Event, EventDetails, EventRepository, RawEventDetails};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::OccupiedSeats;

use super::get_owned_event::OwnedEventOutput;

pub struct CreateEventInput {
    pub actor: Actor,
    pub details: RawEventDetails,
}

/// Creates a draft owned by the organizer who asks.
pub struct CreateEventUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl CreateEventUseCase {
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

    pub async fn execute(&self, input: CreateEventInput) -> Result<OwnedEventOutput, AppError> {
        input.actor.require_organizer()?;
        let now = self.clock.now();
        let details = EventDetails::create(input.details, now)?;
        let event = Event::create(input.actor.user_id(), details, now);

        let mut tx = self.unit_of_work.begin().await?;
        self.event_repo.save(tx.as_mut(), &event).await?;
        tx.commit().await?;

        Ok(OwnedEventOutput {
            event: (&event, OccupiedSeats::none()).into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{Role, UserId};
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;

    use super::*;

    fn fixture() -> (CreateEventUseCase, Arc<InMemoryEventRepository>) {
        let events = Arc::new(InMemoryEventRepository::new());
        let use_case = CreateEventUseCase::new(
            Arc::new(InMemoryUnitOfWork::new()),
            events.clone(),
            Arc::new(FixedClockGateway::starting_now()),
        );
        (use_case, events)
    }

    fn input(user_id: UserId, role: Role, capacity: f64, price: &str) -> CreateEventInput {
        CreateEventInput {
            actor: Actor::create(user_id, role),
            details: RawEventDetails::new(
                Some("Show da Banda X".to_owned()),
                Some("2099-12-05T21:00:00-03:00".to_owned()),
                Some("Bar do Centro".to_owned()),
                Some(capacity),
                Some(price.to_owned()),
            ),
        }
    }

    #[tokio::test]
    async fn create_event_is_draft_owned_by_actor() {
        let (use_case, events) = fixture();
        let organizer = UserId::generate();

        let output = use_case
            .execute(input(organizer, Role::Organizer, 2.0, "100,00"))
            .await
            .unwrap()
            .event;

        assert_eq!(output.status, "draft");
        assert_eq!(output.price_cents, 10_000);
        let saved = events.all();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].id().as_str(), output.id);
        assert_eq!(saved[0].owner_id(), organizer);
        assert_eq!(saved[0].price().cents(), 10_000);
    }

    #[tokio::test]
    async fn create_event_rejects_participant() {
        let (use_case, events) = fixture();

        let err = use_case
            .execute(input(UserId::generate(), Role::Participant, 2.0, "100"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "forbidden");
        assert_eq!(events.count(), 0);
    }

    #[tokio::test]
    async fn create_event_with_invalid_fields_saves_nothing() {
        let (use_case, events) = fixture();

        let err = use_case
            .execute(input(UserId::generate(), Role::Organizer, 0.0, "0"))
            .await
            .unwrap_err();

        assert_eq!(
            err.fields(),
            [
                ("capacity", "invalid_capacity"),
                ("price", "price_not_positive")
            ]
        );
        assert_eq!(events.count(), 0);
    }
}
