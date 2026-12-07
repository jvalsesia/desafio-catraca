//! Background loop that applies the payment gateway's answers when they fall
//! due. Polling the table, instead of keeping a timer per ticket, is what lets
//! an answer that fell due while the process was down be applied by the first
//! tick after it starts.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{MissedTickBehavior, interval};
use usecase::ticket::apply_payment_answers::{
    ApplyPaymentAnswersInput, ApplyPaymentAnswersUseCase,
};

/// Runs the use case every `every`, up to `batch` answers per run, until
/// `shutdown` turns `true` (or its sender goes away). Ignored answers are
/// logged at info level, failures at warn; neither stops the loop.
pub async fn run_payment_answer_worker(
    use_case: Arc<ApplyPaymentAnswersUseCase>,
    every: Duration,
    batch: usize,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut ticker = interval(every);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = ticker.tick() => apply_due_answers(&use_case, batch).await,
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
        }
    }
    tracing::info!("payment answer worker stopped");
}

async fn apply_due_answers(use_case: &ApplyPaymentAnswersUseCase, batch: usize) {
    match use_case
        .execute(ApplyPaymentAnswersInput { max: batch })
        .await
    {
        Ok(output) => {
            for answer in output.applied.iter().filter(|answer| answer.ignored) {
                tracing::info!(
                    ticket_id = %answer.ticket_id,
                    "payment answer ignored: ticket no longer pending"
                );
            }
        }
        Err(err) => tracing::warn!(error = %err, "payment answers could not be applied"),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta, Utc};
    use domain::account::UserId;
    use domain::event::{Capacity, Event, EventDetails, EventName, Price, StartsAt, Venue};
    use domain::shared::unit_of_work::UnitOfWork;
    use domain::ticket::{
        Buyer, CardLast4, OccupiedSeats, PaymentAttempt, PaymentAttemptRepository, PaymentDecision,
        ScheduledPayment, Ticket, TicketRepository, TicketStatus,
    };

    use super::*;
    use crate::gateway::system_clock_gateway::SystemClockGateway;
    use crate::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
    use crate::repository::ticket::in_memory_payment_attempt_repository::InMemoryPaymentAttemptRepository;
    use crate::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    #[tokio::test]
    async fn the_worker_applies_due_answers_until_shutdown() {
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let tickets = Arc::new(InMemoryTicketRepository::new());
        let attempts = Arc::new(InMemoryPaymentAttemptRepository::new());
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(now() + TimeDelta::days(30)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(5),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(UserId::generate(), details, now());
        event.publish(now()).unwrap();
        let ticket = Ticket::create(
            &event,
            &OccupiedSeats::none(),
            Buyer::Participant(UserId::generate()),
            now(),
        )
        .unwrap();
        let attempt = PaymentAttempt::create(
            ticket.id().clone(),
            CardLast4::create("0001").unwrap(),
            ScheduledPayment {
                decision: PaymentDecision::Approve,
                due_at: now() - TimeDelta::seconds(10),
            },
            now(),
        );
        let mut tx = uow.begin().await.unwrap();
        tickets.save(tx.as_mut(), &ticket).await.unwrap();
        attempts.save(tx.as_mut(), &attempt).await.unwrap();
        tx.commit().await.unwrap();
        let use_case = Arc::new(ApplyPaymentAnswersUseCase::new(
            uow,
            tickets.clone(),
            attempts.clone(),
            Arc::new(SystemClockGateway::new()),
        ));
        let (stop, stopped) = watch::channel(false);

        let worker = tokio::spawn(run_payment_answer_worker(
            use_case,
            Duration::from_millis(20),
            100,
            stopped,
        ));
        let mut status = TicketStatus::Pending;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            status = tickets
                .find_by_id(ticket.id())
                .await
                .unwrap()
                .unwrap()
                .status();
            if status == TicketStatus::Confirmed {
                break;
            }
        }

        assert_eq!(status, TicketStatus::Confirmed);
        let stored = attempts.find_by_id(ticket.id()).await.unwrap().unwrap();
        assert!(stored.is_applied());
        stop.send(true).unwrap();
        let finished = tokio::time::timeout(Duration::from_secs(2), worker).await;
        assert!(finished.is_ok(), "the worker must stop on shutdown");
    }

    #[tokio::test]
    async fn the_worker_stops_when_the_shutdown_sender_goes_away() {
        let uow = Arc::new(InMemoryUnitOfWork::new());
        let use_case = Arc::new(ApplyPaymentAnswersUseCase::new(
            uow,
            Arc::new(InMemoryTicketRepository::new()),
            Arc::new(InMemoryPaymentAttemptRepository::new()),
            Arc::new(SystemClockGateway::new()),
        ));
        let (stop, stopped) = watch::channel(false);
        let worker = tokio::spawn(run_payment_answer_worker(
            use_case,
            Duration::from_millis(20),
            100,
            stopped,
        ));

        drop(stop);

        let finished = tokio::time::timeout(Duration::from_secs(2), worker).await;
        assert!(finished.is_ok());
    }
}
