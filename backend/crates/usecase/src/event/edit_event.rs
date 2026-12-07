use std::sync::Arc;

use domain::account::{Actor, ClockGateway};
use domain::event::{EventDetails, EventError, EventId, EventRepository, RawEventDetails};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::TicketRepository;

use super::get_owned_event::OwnedEventOutput;

pub struct EditEventInput {
    pub actor: Actor,
    /// As it came in the path.
    pub event_id: String,
    pub details: RawEventDetails,
}

/// Replaces the fields of one of the actor's events, under its lock. The
/// capacity may not drop below the seats that tickets occupy.
pub struct EditEventUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    ticket_repo: Arc<dyn TicketRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl EditEventUseCase {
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

    pub async fn execute(&self, input: EditEventInput) -> Result<OwnedEventOutput, AppError> {
        input.actor.require_organizer()?;
        let id = EventId::parse(&input.event_id).map_err(|_| EventError::NotFound)?;

        let mut tx = self.unit_of_work.begin().await?;
        let mut event = self
            .event_repo
            .find_by_id_for_update(tx.as_mut(), &id)
            .await?
            .filter(|event| event.is_owned_by(input.actor.user_id()))
            .ok_or(EventError::NotFound)?;
        // A cancelled event is reported as such, whatever the fields hold.
        event.check_editable()?;
        let now = self.clock.now();
        let details = EventDetails::create(input.details, now)?;
        event.edit(details, now)?;
        // Purchases hold this same event lock, so the count cannot grow between
        // here and the commit.
        let occupied = self
            .ticket_repo
            .occupied_seats(tx.as_mut(), event.id())
            .await?;
        occupied.check_capacity(event.capacity())?;
        self.event_repo.save(tx.as_mut(), &event).await?;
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
    use domain::event::{Capacity, Event, EventName, Price, StartsAt, Venue};
    use domain::ticket::{Buyer, Purchase, Ticket, TicketCode, TicketId, TicketStatus};
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    struct Fixture {
        events: Arc<InMemoryEventRepository>,
        tickets: Arc<InMemoryTicketRepository>,
        uow: Arc<InMemoryUnitOfWork>,
        use_case: EditEventUseCase,
        owner: UserId,
        event: Event,
    }

    /// A use case over one stored event, cancelled or still a draft.
    async fn fixture(cancelled: bool) -> Fixture {
        let events = Arc::new(InMemoryEventRepository::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let owner = UserId::generate();
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(Utc::now()),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(2),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(owner, details, Utc::now());
        if cancelled {
            event.publish(Utc::now()).unwrap();
            event.cancel(Utc::now()).unwrap();
        }
        let mut tx = uow.begin().await.unwrap();
        events.save(tx.as_mut(), &event).await.unwrap();
        tx.commit().await.unwrap();
        let use_case = EditEventUseCase::new(
            uow.clone(),
            events.clone(),
            tickets.clone(),
            Arc::new(FixedClockGateway::starting_now()),
        );
        Fixture {
            events,
            tickets,
            uow,
            use_case,
            owner,
            event,
        }
    }

    impl Fixture {
        /// Stores one ticket of the event in `status`.
        async fn ticket(&self, status: TicketStatus) {
            let purchase = Purchase::create(
                self.event.id().clone(),
                Buyer::Participant(UserId::generate()),
                Price::from_trusted(10_000),
                Utc::now(),
            );
            let ticket = Ticket::restore(
                TicketId::generate(),
                TicketCode::generate(),
                status,
                purchase,
                None,
            );
            let mut tx = self.uow.begin().await.unwrap();
            self.tickets.save(tx.as_mut(), &ticket).await.unwrap();
            tx.commit().await.unwrap();
        }
    }

    fn input(user_id: UserId, event_id: &str, capacity: f64, price: &str) -> EditEventInput {
        EditEventInput {
            actor: Actor::create(user_id, Role::Organizer),
            event_id: event_id.to_owned(),
            details: RawEventDetails::new(
                Some("Show novo".to_owned()),
                Some("2099-12-05T21:00:00-03:00".to_owned()),
                Some("Teatro Municipal".to_owned()),
                Some(capacity),
                Some(price.to_owned()),
            ),
        }
    }

    #[tokio::test]
    async fn edit_event_increases_capacity_and_changes_price() {
        let f = fixture(false).await;

        let output = f
            .use_case
            .execute(input(f.owner, f.event.id().as_str(), 10.0, "150,00"))
            .await
            .unwrap()
            .event;

        assert_eq!((output.capacity, output.price_cents), (10, 15_000));
        assert_eq!(output.status, "draft");
        let saved = f.events.find_by_id(f.event.id()).await.unwrap().unwrap();
        assert_eq!(saved.capacity().value(), 10);
        assert_eq!(saved.price().cents(), 15_000);
        assert_eq!(saved.venue().as_str(), "Teatro Municipal");
    }

    #[tokio::test]
    async fn edit_event_of_other_owner_is_not_found() {
        let f = fixture(false).await;

        let err = f
            .use_case
            .execute(input(UserId::generate(), f.event.id().as_str(), 10.0, "1"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "event_not_found");
        let saved = f.events.find_by_id(f.event.id()).await.unwrap();
        assert_eq!(saved, Some(f.event));
    }

    #[tokio::test]
    async fn edit_cancelled_event_reports_cancelled_before_fields() {
        let f = fixture(true).await;

        let err = f
            .use_case
            .execute(input(f.owner, f.event.id().as_str(), 0.0, "abc"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "event_cancelled");
        let saved = f.events.find_by_id(f.event.id()).await.unwrap();
        assert_eq!(saved, Some(f.event));
    }

    #[tokio::test]
    async fn edit_event_with_invalid_fields_saves_nothing_and_frees_the_lock() {
        let f = fixture(false).await;
        let id = f.event.id().as_str();

        let err = f
            .use_case
            .execute(input(f.owner, id, 0.0, "100"))
            .await
            .unwrap_err();

        assert_eq!(err.fields(), [("capacity", "invalid_capacity")]);
        let saved = f.events.find_by_id(f.event.id()).await.unwrap();
        assert_eq!(saved, Some(f.event.clone()));
        let retry = f.use_case.execute(input(f.owner, id, 3.0, "100")).await;
        assert!(retry.is_ok());
    }

    #[tokio::test]
    async fn edit_event_rejects_capacity_below_occupied() {
        let f = fixture(false).await;
        for status in [
            TicketStatus::Pending,
            TicketStatus::Confirmed,
            TicketStatus::Confirmed,
            TicketStatus::Declined,
            TicketStatus::Cancelled,
        ] {
            f.ticket(status).await;
        }
        let id = f.event.id().as_str();

        let err = f
            .use_case
            .execute(input(f.owner, id, 2.0, "100"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "validation_failed");
        assert_eq!(err.fields(), [("capacity", "capacity_below_occupied")]);
        assert_eq!(err.params(), [("occupiedSeats", 3)]);
        let saved = f.events.find_by_id(f.event.id()).await.unwrap();
        assert_eq!(saved, Some(f.event.clone()), "the event is unchanged");

        let output = f
            .use_case
            .execute(input(f.owner, id, 3.0, "100"))
            .await
            .unwrap()
            .event;
        assert_eq!(
            (
                output.capacity,
                output.occupied_seats,
                output.available_seats
            ),
            (3, 3, 0)
        );
        let output = f
            .use_case
            .execute(input(f.owner, id, 10.0, "100"))
            .await
            .unwrap()
            .event;
        assert_eq!((output.occupied_seats, output.available_seats), (3, 7));
    }

    #[tokio::test]
    async fn field_errors_come_before_the_capacity_check() {
        let f = fixture(false).await;
        f.ticket(TicketStatus::Confirmed).await;
        f.ticket(TicketStatus::Confirmed).await;
        f.ticket(TicketStatus::Pending).await;

        let err = f
            .use_case
            .execute(input(f.owner, f.event.id().as_str(), 0.0, "100"))
            .await
            .unwrap_err();

        assert_eq!(err.fields(), [("capacity", "invalid_capacity")]);
        assert!(err.params().is_empty());
    }
}
