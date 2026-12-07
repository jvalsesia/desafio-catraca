use std::sync::Arc;

use domain::account::ClockGateway;
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{PaymentAttemptRepository, PaymentOutcome, TicketRepository};
use serde::Serialize;

pub struct ApplyPaymentAnswersInput {
    /// The most answers to apply in this run.
    pub max: usize,
}

/// One gateway answer that was applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedPaymentOutput {
    pub ticket_id: String,
    /// `confirmed`, `declined` or `ignored`.
    pub outcome: &'static str,
    /// The ticket was no longer pending, so the answer changed nothing.
    pub ignored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApplyPaymentAnswersOutput {
    pub applied: Vec<AppliedPaymentOutput>,
}

/// Applies the gateway answers that have fallen due, oldest first, one
/// transaction each. An answer only ever moves a ticket out of `pending`: for a
/// ticket that was cancelled, refunded or already answered it is recorded as
/// ignored (R08, R11). Answers that fell due while the application was down are
/// applied by the first run after it starts.
pub struct ApplyPaymentAnswersUseCase {
    unit_of_work: Arc<dyn UnitOfWork>,
    ticket_repo: Arc<dyn TicketRepository>,
    attempt_repo: Arc<dyn PaymentAttemptRepository>,
    clock: Arc<dyn ClockGateway>,
}

impl ApplyPaymentAnswersUseCase {
    pub fn new(
        unit_of_work: Arc<dyn UnitOfWork>,
        ticket_repo: Arc<dyn TicketRepository>,
        attempt_repo: Arc<dyn PaymentAttemptRepository>,
        clock: Arc<dyn ClockGateway>,
    ) -> Self {
        Self {
            unit_of_work,
            ticket_repo,
            attempt_repo,
            clock,
        }
    }

    pub async fn execute(
        &self,
        input: ApplyPaymentAnswersInput,
    ) -> Result<ApplyPaymentAnswersOutput, AppError> {
        let mut applied = Vec::new();
        while applied.len() < input.max {
            let mut tx = self.unit_of_work.begin().await?;
            let now = self.clock.now();
            let Some(mut attempt) = self.attempt_repo.claim_next_due(tx.as_mut(), now).await?
            else {
                break;
            };
            let outcome = match self
                .ticket_repo
                .find_by_id_for_update(tx.as_mut(), attempt.ticket_id())
                .await?
            {
                Some(mut ticket) => {
                    let outcome = ticket.apply_payment(attempt.decision());
                    if outcome != PaymentOutcome::Ignored {
                        self.ticket_repo.save(tx.as_mut(), &ticket).await?;
                    }
                    outcome
                }
                None => PaymentOutcome::Ignored,
            };
            attempt.mark_applied(outcome, now);
            self.attempt_repo.save(tx.as_mut(), &attempt).await?;
            tx.commit().await?;
            applied.push(AppliedPaymentOutput {
                ticket_id: attempt.ticket_id().to_string(),
                outcome: outcome.as_str(),
                ignored: outcome == PaymentOutcome::Ignored,
            });
        }
        Ok(ApplyPaymentAnswersOutput { applied })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::{DateTime, TimeDelta, Utc};
    use domain::account::UserId;
    use domain::event::{Capacity, Event, EventDetails, EventName, Price, StartsAt, Venue};
    use domain::ticket::{
        Buyer, CardLast4, OccupiedSeats, PaymentAttempt, PaymentDecision, ScheduledPayment, Ticket,
        TicketStatus,
    };
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use infra::repository::ticket::in_memory_payment_attempt_repository::InMemoryPaymentAttemptRepository;
    use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    use super::*;

    struct Fixture {
        use_case: ApplyPaymentAnswersUseCase,
        uow: Arc<InMemoryUnitOfWork>,
        tickets: Arc<InMemoryTicketRepository>,
        attempts: Arc<InMemoryPaymentAttemptRepository>,
        clock: Arc<FixedClockGateway>,
        event: Event,
    }

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    fn fixture() -> Fixture {
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
        let attempts = Arc::new(InMemoryPaymentAttemptRepository::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(now() + TimeDelta::days(30)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(10),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(UserId::generate(), details, now());
        event.publish(now()).unwrap();
        Fixture {
            use_case: ApplyPaymentAnswersUseCase::new(
                uow.clone(),
                tickets.clone(),
                attempts.clone(),
                clock.clone(),
            ),
            uow,
            tickets,
            attempts,
            clock,
            event,
        }
    }

    impl Fixture {
        /// A pending ticket whose answer falls due `due_in` from the clock.
        async fn pending(&self, decision: PaymentDecision, due_in: TimeDelta) -> Ticket {
            let buyer = Buyer::Participant(UserId::generate());
            let ticket = Ticket::create(&self.event, &OccupiedSeats::none(), buyer, now()).unwrap();
            let attempt = PaymentAttempt::create(
                ticket.id().clone(),
                CardLast4::create("0001").unwrap(),
                ScheduledPayment {
                    decision,
                    due_at: self.clock.now() + due_in,
                },
                now(),
            );
            let mut tx = self.uow.begin().await.unwrap();
            self.tickets.save(tx.as_mut(), &ticket).await.unwrap();
            self.attempts.save(tx.as_mut(), &attempt).await.unwrap();
            tx.commit().await.unwrap();
            ticket
        }

        async fn status_of(&self, ticket: &Ticket) -> TicketStatus {
            self.tickets
                .find_by_id(ticket.id())
                .await
                .unwrap()
                .unwrap()
                .status()
        }

        async fn run(&self) -> ApplyPaymentAnswersOutput {
            self.use_case
                .execute(ApplyPaymentAnswersInput { max: 100 })
                .await
                .unwrap()
        }
    }

    #[tokio::test]
    async fn answers_apply_only_once_due() {
        let f = fixture();
        let approve = f
            .pending(PaymentDecision::Approve, TimeDelta::seconds(3))
            .await;
        let decline = f
            .pending(PaymentDecision::Decline, TimeDelta::seconds(3))
            .await;

        assert!(f.run().await.applied.is_empty());
        assert_eq!(f.status_of(&approve).await, TicketStatus::Pending);

        f.clock.advance(Duration::from_secs(3));
        let output = f.run().await;

        assert_eq!(output.applied.len(), 2);
        assert_eq!(f.status_of(&approve).await, TicketStatus::Confirmed);
        assert_eq!(f.status_of(&decline).await, TicketStatus::Declined);
        assert!(output.applied.iter().all(|a| !a.ignored));
        for ticket in [&approve, &decline] {
            let attempt = f.attempts.find_by_id(ticket.id()).await.unwrap().unwrap();
            assert!(attempt.is_applied());
        }
        // Applied attempts are not applied again.
        assert!(f.run().await.applied.is_empty());
    }

    #[tokio::test]
    async fn overdue_attempts_are_applied_on_first_run() {
        let f = fixture();
        let tickets = [
            f.pending(PaymentDecision::Approve, TimeDelta::seconds(-10))
                .await,
            f.pending(PaymentDecision::Decline, TimeDelta::seconds(-10))
                .await,
            f.pending(PaymentDecision::Approve, TimeDelta::seconds(-10))
                .await,
        ];

        let output = f.run().await;

        assert_eq!(output.applied.len(), 3);
        let statuses = [
            f.status_of(&tickets[0]).await,
            f.status_of(&tickets[1]).await,
            f.status_of(&tickets[2]).await,
        ];
        assert_eq!(
            statuses,
            [
                TicketStatus::Confirmed,
                TicketStatus::Declined,
                TicketStatus::Confirmed
            ]
        );
    }

    #[tokio::test]
    async fn an_answer_for_a_settled_ticket_is_recorded_as_ignored() {
        let f = fixture();
        let mut cancelled = f
            .pending(PaymentDecision::Approve, TimeDelta::seconds(5))
            .await;
        cancelled.settle_for_cancelled_event();
        let mut tx = f.uow.begin().await.unwrap();
        f.tickets.save(tx.as_mut(), &cancelled).await.unwrap();
        tx.commit().await.unwrap();

        f.clock.advance(Duration::from_secs(6));
        let output = f.run().await;

        assert_eq!(f.status_of(&cancelled).await, TicketStatus::Cancelled);
        let attempt = f
            .attempts
            .find_by_id(cancelled.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(attempt.outcome(), Some(PaymentOutcome::Ignored));
        assert!(attempt.is_applied());
        assert_eq!(
            output.applied,
            [AppliedPaymentOutput {
                ticket_id: cancelled.id().to_string(),
                outcome: "ignored",
                ignored: true,
            }]
        );
    }

    #[tokio::test]
    async fn a_run_applies_at_most_max_answers() {
        let f = fixture();
        for _ in 0..3 {
            f.pending(PaymentDecision::Approve, TimeDelta::seconds(-1))
                .await;
        }

        let first = f
            .use_case
            .execute(ApplyPaymentAnswersInput { max: 2 })
            .await
            .unwrap();
        let second = f.run().await;

        assert_eq!((first.applied.len(), second.applied.len()), (2, 1));
    }
}
