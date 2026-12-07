use std::sync::Arc;

use domain::account::{Actor, ClockGateway, Email};
use domain::event::{EventId, EventRepository};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::{Transaction, UnitOfWork};
use domain::ticket::{
    Buyer, CardNumber, PaymentAttempt, PaymentAttemptRepository, PaymentGateway, Ticket,
    TicketError, TicketRepository,
};
use serde::Serialize;

/// How many times a ticket is saved before giving up on finding a free code.
const MAX_SAVE_ATTEMPTS: usize = 5;

/// Who is buying, and through which channel.
pub enum PurchaseBuyer {
    /// A logged-in participant of the storefront.
    Storefront(Actor),
    /// A partner buying for someone, who is known by e-mail only.
    Partner { buyer_email: String },
}

pub struct PurchaseTicketInput {
    /// As it came in the request.
    pub event_id: String,
    /// 16 digits, as it came in the request.
    pub card_number: String,
    pub buyer: PurchaseBuyer,
}

/// What the storefront and the partner API answer: the ticket exists and is
/// waiting for the gateway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseTicketOutput {
    pub ticket_id: String,
    pub code: String,
    pub status: &'static str,
}

/// Sells one ticket of a published event with a free seat, under the event's
/// lock, and schedules the gateway's answer without waiting for it (R05–R07).
pub struct PurchaseTicketUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    event_repo: Arc<dyn EventRepository>,
    ticket_repo: Arc<dyn TicketRepository>,
    attempt_repo: Arc<dyn PaymentAttemptRepository>,
    gateway: Arc<dyn PaymentGateway>,
    clock: Arc<dyn ClockGateway>,
}

impl PurchaseTicketUseCase {
    pub fn new(
        unit_of_work: Arc<dyn UnitOfWork>,
        event_repo: Arc<dyn EventRepository>,
        ticket_repo: Arc<dyn TicketRepository>,
        attempt_repo: Arc<dyn PaymentAttemptRepository>,
        gateway: Arc<dyn PaymentGateway>,
        clock: Arc<dyn ClockGateway>,
    ) -> Self {
        Self {
            unit_of_work,
            event_repo,
            ticket_repo,
            attempt_repo,
            gateway,
            clock,
        }
    }

    pub async fn execute(
        &self,
        input: PurchaseTicketInput,
    ) -> Result<PurchaseTicketOutput, AppError> {
        let buyer = match input.buyer {
            PurchaseBuyer::Storefront(actor) => {
                actor.require_participant()?;
                Buyer::Participant(actor.user_id())
            }
            PurchaseBuyer::Partner { buyer_email } => Buyer::Partner(
                Email::create(&buyer_email).map_err(|_| TicketError::InvalidRequest)?,
            ),
        };
        let card = CardNumber::create(&input.card_number)?;
        let event_id =
            EventId::parse(&input.event_id).map_err(|_| TicketError::EventNotAvailable)?;

        // The event row is the lock that serializes every change of its seats.
        let mut tx = self.unit_of_work.begin().await?;
        let event = self
            .event_repo
            .find_by_id_for_update(tx.as_mut(), &event_id)
            .await?
            .ok_or(TicketError::EventNotAvailable)?;
        let occupied = self
            .ticket_repo
            .occupied_seats(tx.as_mut(), event.id())
            .await?;
        let now = self.clock.now();
        let mut ticket = Ticket::create(&event, &occupied, buyer, now)?;
        let scheduled = self.gateway.schedule(&card, now);
        let attempt = PaymentAttempt::create(ticket.id().clone(), card.last4(), scheduled, now);

        self.save_with_free_code(tx.as_mut(), &mut ticket).await?;
        self.attempt_repo.save(tx.as_mut(), &attempt).await?;
        tx.commit().await?;

        Ok(PurchaseTicketOutput {
            ticket_id: ticket.id().to_string(),
            code: ticket.code().as_str().to_owned(),
            status: ticket.status().as_str(),
        })
    }

    /// Saves the ticket, drawing a new code each time the previous one turns
    /// out to belong to another ticket, up to [`MAX_SAVE_ATTEMPTS`] saves.
    async fn save_with_free_code(
        &self,
        tx: &mut dyn Transaction,
        ticket: &mut Ticket,
    ) -> Result<(), AppError> {
        let mut attempts = 1;
        loop {
            match self.ticket_repo.save(tx, ticket).await {
                Err(err) if TicketError::is_code_taken(&err) => {
                    if attempts >= MAX_SAVE_ATTEMPTS {
                        return Err(AppError::internal(
                            "no free ticket code after several attempts",
                        ));
                    }
                    ticket.reissue_code();
                    attempts += 1;
                }
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta, Utc};
    use domain::account::{Role, UserId};
    use domain::event::{Capacity, Event, EventDetails, EventName, Price, StartsAt, Venue};
    use domain::ticket::{PaymentDecision, TicketStatus};
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::gateway::fixed_payment_gateway::FixedPaymentGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
    use infra::repository::ticket::in_memory_payment_attempt_repository::InMemoryPaymentAttemptRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    struct Fixture {
        use_case: PurchaseTicketUseCase,
        uow: Arc<InMemoryUnitOfWork>,
        events: Arc<InMemoryEventRepository>,
        tickets: Arc<InMemoryTicketRepository>,
        attempts: Arc<InMemoryPaymentAttemptRepository>,
        clock: Arc<FixedClockGateway>,
    }

    fn fixture() -> Fixture {
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let events = Arc::new(InMemoryEventRepository::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
        let attempts = Arc::new(InMemoryPaymentAttemptRepository::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
        let use_case = PurchaseTicketUseCase::new(
            uow.clone(),
            events.clone(),
            tickets.clone(),
            attempts.clone(),
            Arc::new(FixedPaymentGateway::new(
                PaymentDecision::Approve,
                TimeDelta::seconds(3),
            )),
            clock.clone(),
        );
        Fixture {
            use_case,
            uow,
            events,
            tickets,
            attempts,
            clock,
        }
    }

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    impl Fixture {
        /// A stored event with `capacity` seats at R$ 100,00.
        async fn event(&self, capacity: i32, publish: bool) -> String {
            let details = EventDetails::from_trusted(
                EventName::from_trusted("Show".to_owned()),
                StartsAt::from_trusted(now() + TimeDelta::days(30)),
                Venue::from_trusted("Bar do Centro".to_owned()),
                Capacity::from_trusted(capacity),
                Price::from_trusted(10_000),
            );
            let mut event = Event::create(UserId::generate(), details, now());
            if publish {
                event.publish(now()).unwrap();
            }
            let mut tx = self.uow.begin().await.unwrap();
            self.events.save(tx.as_mut(), &event).await.unwrap();
            tx.commit().await.unwrap();
            event.id().to_string()
        }
    }

    fn partner(event_id: &str, email: &str, card: &str) -> PurchaseTicketInput {
        PurchaseTicketInput {
            event_id: event_id.to_owned(),
            card_number: card.to_owned(),
            buyer: PurchaseBuyer::Partner {
                buyer_email: email.to_owned(),
            },
        }
    }

    const CARD: &str = "4000000000000001";

    #[tokio::test]
    async fn purchase_creates_a_pending_ticket_and_schedules_the_answer() {
        let f = fixture();
        let event_id = f.event(2, true).await;

        let output = f
            .use_case
            .execute(partner(&event_id, "ana@example.com", CARD))
            .await
            .unwrap();

        assert_eq!(output.status, "pending");
        assert!(output.ticket_id.starts_with("tkt_"));
        assert_eq!(output.code.len(), 8);
        let ticket = &f.tickets.all()[0];
        assert_eq!(ticket.id().as_str(), output.ticket_id);
        assert_eq!(ticket.status(), TicketStatus::Pending);
        assert_eq!(ticket.purchase().price_paid().cents(), 10_000);
        let attempt = &f.attempts.all()[0];
        assert_eq!(attempt.ticket_id(), ticket.id());
        assert_eq!(attempt.card_last4().as_str(), "0001");
        assert_eq!(attempt.due_at(), f.clock.now() + TimeDelta::seconds(3));
        assert!(!attempt.is_applied());
    }

    #[tokio::test]
    async fn purchase_storefront_requires_participant() {
        let f = fixture();
        let event_id = f.event(2, true).await;
        let organizer = Actor::create(UserId::generate(), Role::Organizer);
        let participant = Actor::create(UserId::generate(), Role::Participant);
        let by = |actor| PurchaseTicketInput {
            event_id: event_id.clone(),
            card_number: CARD.to_owned(),
            buyer: PurchaseBuyer::Storefront(actor),
        };

        let err = f.use_case.execute(by(organizer)).await.unwrap_err();
        assert_eq!(err.code(), "forbidden");
        assert_eq!(f.tickets.count(), 0);

        f.use_case.execute(by(participant)).await.unwrap();
        let ticket = &f.tickets.all()[0];
        assert_eq!(
            ticket.purchase().buyer().user_id(),
            Some(participant.user_id())
        );
    }

    #[tokio::test]
    async fn purchase_error_order() {
        let f = fixture();
        let draft = f.event(1, false).await;
        let published = f.event(1, true).await;
        let organizer = Actor::create(UserId::generate(), Role::Organizer);

        // Shape comes before any lookup.
        for event_id in ["evt_zzzzzzzzzz", "not-an-id", draft.as_str()] {
            let err = f
                .use_case
                .execute(partner(event_id, "ana@example.com", "123"))
                .await
                .unwrap_err();
            assert_eq!(err.code(), "invalid_request", "{event_id}");
            assert!(err.fields().is_empty());
        }
        let err = f
            .use_case
            .execute(partner(&published, "ana@", CARD))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "invalid_request");
        // The role comes before the shape.
        let err = f
            .use_case
            .execute(PurchaseTicketInput {
                event_id: published.clone(),
                card_number: "123".to_owned(),
                buyer: PurchaseBuyer::Storefront(organizer),
            })
            .await
            .unwrap_err();
        assert_eq!(err.code(), "forbidden");

        // Then availability, then seats.
        for event_id in [draft.as_str(), "evt_zzzzzzzzzz", "not-an-id"] {
            let err = f
                .use_case
                .execute(partner(event_id, "ana@example.com", CARD))
                .await
                .unwrap_err();
            assert_eq!(err.code(), "event_not_available", "{event_id}");
        }
        f.use_case
            .execute(partner(&published, "ana@example.com", CARD))
            .await
            .unwrap();
        let err = f
            .use_case
            .execute(partner(&published, "bia@example.com", CARD))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "sold_out");
        assert_eq!((f.tickets.count(), f.attempts.count()), (1, 1));
    }

    #[tokio::test]
    async fn purchase_reissues_code_on_collision() {
        let f = fixture();
        let event_id = f.event(5, true).await;

        f.tickets.force_code_taken(2);
        let output = f
            .use_case
            .execute(partner(&event_id, "ana@example.com", CARD))
            .await
            .unwrap();
        assert_eq!(f.tickets.count(), 1);
        assert_eq!(f.attempts.count(), 1);
        assert_eq!(f.tickets.all()[0].code().as_str(), output.code);

        f.tickets.force_code_taken(5);
        let err = f
            .use_case
            .execute(partner(&event_id, "bia@example.com", CARD))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "internal_error");
        assert_eq!(f.tickets.count(), 1, "no ticket after five collisions");
        assert_eq!(f.attempts.count(), 1);

        // The lock was released: the next purchase goes through.
        f.use_case
            .execute(partner(&event_id, "cris@example.com", CARD))
            .await
            .unwrap();
    }
}
