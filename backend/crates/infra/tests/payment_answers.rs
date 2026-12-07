//! The gateway's answers and the use case that applies them, through the real
//! use cases over PostgreSQL.

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use domain::account::{
    Actor, ClockGateway, Email, PasswordHash, Role, User, UserId, UserName, UserRepository,
};
use domain::event::{EventRepository, RawEventDetails};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{
    PaymentAttemptRepository, PaymentDecision, PaymentGateway, TicketQueries, TicketRepository,
};
use infra::gateway::fixed_clock_gateway::FixedClockGateway;
use infra::gateway::fixed_payment_gateway::FixedPaymentGateway;
use infra::gateway::simulated_payment_gateway::SimulatedPaymentGateway;
use infra::gateway::system_clock_gateway::SystemClockGateway;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::queries::event::pg_event_queries::PgEventQueries;
use infra::queries::ticket::pg_ticket_queries::PgTicketQueries;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_payment_attempt_repository::PgPaymentAttemptRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;
use usecase::event::cancel_event::{CancelEventInput, CancelEventUseCase};
use usecase::event::create_event::{CreateEventInput, CreateEventUseCase};
use usecase::event::get_owned_event::{GetOwnedEventInput, GetOwnedEventUseCase};
use usecase::event::publish_event::{PublishEventInput, PublishEventUseCase};
use usecase::ticket::apply_payment_answers::{
    ApplyPaymentAnswersInput, ApplyPaymentAnswersOutput, ApplyPaymentAnswersUseCase,
};
use usecase::ticket::purchase_ticket::{PurchaseBuyer, PurchaseTicketInput, PurchaseTicketUseCase};

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

const CARD: &str = "4000000000000001";

/// Everything the scenarios need, over one PostgreSQL database. `buy_approve`
/// and `buy_decline` schedule their answer 3 s after the fixed clock.
struct App {
    pool: PgPool,
    clock: Arc<FixedClockGateway>,
    organizer: Actor,
    create: CreateEventUseCase,
    publish: PublishEventUseCase,
    cancel: CancelEventUseCase,
    get: GetOwnedEventUseCase,
    buy_approve: PurchaseTicketUseCase,
    buy_decline: PurchaseTicketUseCase,
    apply: ApplyPaymentAnswersUseCase,
}

impl App {
    async fn assemble(pool: PgPool) -> Result<Self, AppError> {
        let organizer = User::restore(
            UserId::generate(),
            UserName::from_trusted("Organizador".to_owned()),
            Email::from_trusted("organizador@x.com".to_owned()),
            Role::Organizer,
            PasswordHash::from_trusted("$argon2id$stub".to_owned()),
            Utc::now(),
        );
        PgUserRepository::new(pool.clone()).save(&organizer).await?;
        let uow: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
        let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
        let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool.clone()));
        let attempts: Arc<dyn PaymentAttemptRepository> =
            Arc::new(PgPaymentAttemptRepository::new(pool.clone()));
        let ticket_queries: Arc<dyn TicketQueries> = Arc::new(PgTicketQueries::new(pool.clone()));
        let clock = Arc::new(FixedClockGateway::starting_now());
        let now: Arc<dyn ClockGateway> = clock.clone();
        let buying = |decision| {
            let gateway: Arc<dyn PaymentGateway> =
                Arc::new(FixedPaymentGateway::new(decision, TimeDelta::seconds(3)));
            PurchaseTicketUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                attempts.clone(),
                gateway,
                now.clone(),
            )
        };
        Ok(Self {
            organizer: Actor::create(organizer.id(), Role::Organizer),
            create: CreateEventUseCase::new(uow.clone(), events.clone(), now.clone()),
            publish: PublishEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                now.clone(),
            ),
            cancel: CancelEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                now.clone(),
            ),
            get: GetOwnedEventUseCase::new(
                Arc::new(PgEventQueries::new(pool.clone())),
                ticket_queries,
            ),
            buy_approve: buying(PaymentDecision::Approve),
            buy_decline: buying(PaymentDecision::Decline),
            apply: ApplyPaymentAnswersUseCase::new(uow, tickets, attempts, now),
            clock,
            pool,
        })
    }

    /// A published event of the organizer.
    async fn published(&self, capacity: f64) -> TestResult<String> {
        let details = RawEventDetails::new(
            Some("Show".to_owned()),
            Some((Utc::now() + TimeDelta::days(30)).to_rfc3339()),
            Some("Bar do Centro".to_owned()),
            Some(capacity),
            Some("100,00".to_owned()),
        );
        let input = CreateEventInput {
            actor: self.organizer,
            details,
        };
        let id = self.create.execute(input).await?.event.id;
        let input = PublishEventInput {
            actor: self.organizer,
            event_id: id.clone(),
        };
        self.publish.execute(input).await?;
        Ok(id)
    }

    async fn buy(&self, use_case: &PurchaseTicketUseCase, event_id: &str) -> TestResult<String> {
        let input = PurchaseTicketInput {
            event_id: event_id.to_owned(),
            card_number: CARD.to_owned(),
            buyer: PurchaseBuyer::Partner {
                buyer_email: "ana@example.com".to_owned(),
            },
        };
        Ok(use_case.execute(input).await?.ticket_id)
    }

    async fn cancel(&self, event_id: &str) -> TestResult<()> {
        let input = CancelEventInput {
            actor: self.organizer,
            event_id: event_id.to_owned(),
        };
        self.cancel.execute(input).await?;
        Ok(())
    }

    async fn seats(&self, event_id: &str) -> TestResult<(i64, i64)> {
        let input = GetOwnedEventInput {
            actor: self.organizer,
            event_id: event_id.to_owned(),
        };
        let event = self.get.execute(input).await?.event;
        Ok((event.occupied_seats, event.available_seats))
    }

    async fn run_answers(&self) -> TestResult<ApplyPaymentAnswersOutput> {
        Ok(self
            .apply
            .execute(ApplyPaymentAnswersInput { max: 100 })
            .await?)
    }

    fn advance(&self, seconds: u64) {
        self.clock.advance(Duration::from_secs(seconds));
    }

    async fn status(&self, ticket_id: &str) -> TestResult<String> {
        let status = sqlx::query_scalar("SELECT status FROM tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(status)
    }

    async fn outcome(&self, ticket_id: &str) -> TestResult<(Option<String>, bool)> {
        let outcome = sqlx::query_as(
            "SELECT outcome, applied_at IS NOT NULL FROM payment_attempts WHERE ticket_id = $1",
        )
        .bind(ticket_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(outcome)
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn declined_ticket_frees_its_seat(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();
    let confirmed = app.buy(&app.buy_approve, &event_id).await.unwrap();
    app.advance(3);
    app.run_answers().await.unwrap();
    let pending = app.buy(&app.buy_decline, &event_id).await.unwrap();
    assert_eq!(app.status(&confirmed).await.unwrap(), "confirmed");
    assert_eq!(app.status(&pending).await.unwrap(), "pending");

    assert_eq!(app.seats(&event_id).await.unwrap(), (2, 0));

    app.advance(3);
    app.run_answers().await.unwrap();
    assert_eq!(app.status(&pending).await.unwrap(), "declined");
    assert_eq!(app.seats(&event_id).await.unwrap(), (1, 1));

    app.cancel(&event_id).await.unwrap();
    assert_eq!(app.seats(&event_id).await.unwrap(), (0, 0));
}

#[sqlx::test(migrations = "../../migrations")]
async fn late_answer_after_cancellation_is_ignored(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();
    let ticket = app.buy(&app.buy_approve, &event_id).await.unwrap();
    app.cancel(&event_id).await.unwrap();
    assert_eq!(app.status(&ticket).await.unwrap(), "cancelled");

    app.advance(10);
    let output = app.run_answers().await.unwrap();

    assert_eq!(app.status(&ticket).await.unwrap(), "cancelled");
    assert_eq!(
        app.outcome(&ticket).await.unwrap(),
        (Some("ignored".to_owned()), true)
    );
    let ignored: Vec<_> = output
        .applied
        .iter()
        .filter(|answer| answer.ignored)
        .map(|answer| answer.ticket_id.as_str())
        .collect();
    assert_eq!(ignored, [ticket.as_str()]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn overdue_attempts_are_applied_on_first_run(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(5.0).await.unwrap();
    let first = app.buy(&app.buy_approve, &event_id).await.unwrap();
    let second = app.buy(&app.buy_decline, &event_id).await.unwrap();
    let third = app.buy(&app.buy_approve, &event_id).await.unwrap();

    // The application was down: the answers fell due 10 s ago and nothing ran.
    app.advance(13);
    let output = app.run_answers().await.unwrap();

    assert_eq!(output.applied.len(), 3);
    assert_eq!(app.status(&first).await.unwrap(), "confirmed");
    assert_eq!(app.status(&second).await.unwrap(), "declined");
    assert_eq!(app.status(&third).await.unwrap(), "confirmed");
    for ticket in [&first, &second, &third] {
        assert!(app.outcome(ticket).await.unwrap().1, "{ticket}");
    }
}

/// How long after its purchase each ticket was seen to leave `pending`, with
/// the gateway's delays scaled by 0.1 and the answers applied every 50 ms.
#[sqlx::test(migrations = "../../migrations")]
async fn gateway_answers_follow_card_endings(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event_id = app.published(10.0).await.unwrap();
    let uow: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
    let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
    let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool.clone()));
    let attempts: Arc<dyn PaymentAttemptRepository> =
        Arc::new(PgPaymentAttemptRepository::new(pool.clone()));
    let clock: Arc<dyn ClockGateway> = Arc::new(SystemClockGateway::new());
    let gateway: Arc<dyn PaymentGateway> = Arc::new(SimulatedPaymentGateway::with_time_scale(0.1));
    let purchase = PurchaseTicketUseCase::new(
        uow.clone(),
        events,
        tickets.clone(),
        attempts.clone(),
        gateway,
        clock.clone(),
    );
    let answers = Arc::new(ApplyPaymentAnswersUseCase::new(
        uow, tickets, attempts, clock,
    ));
    let worker = tokio::spawn({
        let answers = answers.clone();
        async move {
            loop {
                answers
                    .execute(ApplyPaymentAnswersInput { max: 100 })
                    .await
                    .unwrap();
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    });

    // (card ending, final status, window in seconds)
    let table = [
        ("0001", "confirmed", (0.2, 0.5)),
        ("0002", "declined", (0.2, 0.5)),
        ("0003", "confirmed", (3.0, 4.0)),
        ("0004", "declined", (3.0, 4.0)),
        ("9999", "declined", (0.2, 0.5)),
    ];
    let mut bought = Vec::new();
    for (ending, expected, window) in table {
        let before = Instant::now();
        let ticket_id = purchase
            .execute(PurchaseTicketInput {
                event_id: event_id.clone(),
                card_number: format!("400000000000{ending}"),
                buyer: PurchaseBuyer::Partner {
                    buyer_email: "ana@example.com".to_owned(),
                },
            })
            .await
            .unwrap()
            .ticket_id;
        bought.push((
            ending,
            expected,
            window,
            ticket_id,
            before,
            Instant::now(),
            None,
        ));
    }
    // Poll until every ticket changed, noting when each was first seen changed.
    let give_up = Instant::now() + Duration::from_secs(10);
    while bought.iter().any(|ticket| ticket.6.is_none()) && Instant::now() < give_up {
        for ticket in &mut bought {
            if ticket.6.is_none() && app.status(&ticket.3).await.unwrap() != "pending" {
                ticket.6 = Some(Instant::now());
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    worker.abort();

    for (ending, expected, (from, to), ticket_id, started, returned, changed) in bought {
        let changed = changed.unwrap_or_else(|| panic!("{ending}: still pending after 10 s"));
        assert_eq!(app.status(&ticket_id).await.unwrap(), expected, "{ending}");
        let since_start = changed.duration_since(started).as_secs_f64();
        let since_return = changed.duration_since(returned).as_secs_f64();
        assert!(
            since_start >= from,
            "{ending}: answered after {since_start} s, before its window of {from} s"
        );
        assert!(
            since_return <= to + 0.2,
            "{ending}: answered {since_return} s after the purchase, after its window of {to} s + 0.2 s"
        );
    }
}
