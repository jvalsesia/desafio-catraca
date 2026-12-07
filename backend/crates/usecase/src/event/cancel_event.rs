use std::sync::Arc;

use domain::account::{Actor, ClockGateway};
use domain::event::{EventError, EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{OccupiedSeats, TicketRepository};

use super::get_owned_event::OwnedEventOutput;

pub struct CancelEventInput {
    pub actor: Actor,
    /// As it came in the path.
    pub event_id: String,
}

/// Cancels one of the actor's published events, for good, under its lock, and
/// settles its tickets in the same transaction: confirmed ones are refunded,
/// pending ones cancelled (R11).
pub struct CancelEventUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    ticket_repo: Arc<dyn TicketRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl CancelEventUseCase {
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
        // Ticket rows are locked in id order, after the event: a gateway answer
        // for one of them waits and then finds it settled.
        let active = self
            .ticket_repo
            .find_active_for_update(tx.as_mut(), event.id())
            .await?;
        for mut ticket in active {
            if ticket.settle_for_cancelled_event() {
                self.ticket_repo.save(tx.as_mut(), &ticket).await?;
            }
        }
        self.event_repo.save(tx.as_mut(), &event).await?;
        tx.commit().await?;

        Ok(OwnedEventOutput {
            event: (&event, OccupiedSeats::none()).into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use domain::account::{Role, UserId};
    use domain::event::{
        Capacity, Event, EventDetails, EventId, EventName, Price, StartsAt, Venue,
    };
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;

    use domain::ticket::{Buyer, Purchase, Ticket, TicketCode, TicketId, TicketStatus};
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::super::publish_event::{PublishEventInput, PublishEventUseCase};
    use super::*;

    struct Fixture {
        publish: PublishEventUseCase,
        cancel: CancelEventUseCase,
        tickets: Arc<InMemoryTicketRepository>,
        uow: Arc<InMemoryUnitOfWork>,
        owner: UserId,
        event_id: String,
    }

    /// Both transitions over one stored draft.
    async fn fixture() -> Fixture {
        let events = Arc::new(InMemoryEventRepository::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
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
            publish: PublishEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            ),
            cancel: CancelEventUseCase::new(uow.clone(), events, tickets.clone(), clock),
            tickets,
            uow,
            owner,
            event_id: event.id().to_string(),
        }
    }

    impl Fixture {
        /// Stores one ticket of the event in `status`.
        async fn ticket(&self, status: TicketStatus) -> TicketId {
            let purchase = Purchase::create(
                EventId::parse(&self.event_id).unwrap(),
                Buyer::Participant(UserId::generate()),
                Price::from_trusted(10_000),
                Utc::now(),
            );
            let id = TicketId::generate();
            let ticket =
                Ticket::restore(id.clone(), TicketCode::generate(), status, purchase, None);
            let mut tx = self.uow.begin().await.unwrap();
            self.tickets.save(tx.as_mut(), &ticket).await.unwrap();
            tx.commit().await.unwrap();
            id
        }

        async fn status_of(&self, id: &TicketId) -> TicketStatus {
            self.tickets.find_by_id(id).await.unwrap().unwrap().status()
        }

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

    #[tokio::test]
    async fn cancel_event_settles_tickets() {
        let f = fixture().await;
        f.publish(f.owner, Role::Organizer).await.unwrap();
        let confirmed = f.ticket(TicketStatus::Confirmed).await;
        let pending = f.ticket(TicketStatus::Pending).await;
        let declined = f.ticket(TicketStatus::Declined).await;

        let output = f
            .cancel
            .execute(CancelEventInput {
                actor: Actor::create(f.owner, Role::Organizer),
                event_id: f.event_id.clone(),
            })
            .await
            .unwrap()
            .event;

        assert_eq!(f.status_of(&confirmed).await, TicketStatus::Refunded);
        assert_eq!(f.status_of(&pending).await, TicketStatus::Cancelled);
        assert_eq!(f.status_of(&declined).await, TicketStatus::Declined);
        assert_eq!(output.status, "cancelled");
        assert_eq!((output.occupied_seats, output.available_seats), (0, 0));
    }

    #[tokio::test]
    async fn a_rejected_cancellation_leaves_the_tickets_alone() {
        let f = fixture().await;
        // A draft cannot be cancelled, so nothing is settled.
        let pending = f.ticket(TicketStatus::Pending).await;

        let result = f.cancel(f.owner, Role::Organizer).await;

        assert_eq!(result, Err("event_not_published"));
        assert_eq!(f.status_of(&pending).await, TicketStatus::Pending);
    }
}
