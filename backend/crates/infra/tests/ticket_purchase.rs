//! The purchase operation, through the real use cases over PostgreSQL, with the
//! simulated gateway at its real delays and the system clock.

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use domain::account::{
    Actor, ClockGateway, Email, PasswordHash, Role, User, UserName, UserRepository,
};
use domain::event::{EventRepository, RawEventDetails};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{PaymentAttemptRepository, PaymentGateway, TicketRepository};
use infra::gateway::simulated_payment_gateway::SimulatedPaymentGateway;
use infra::gateway::system_clock_gateway::SystemClockGateway;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_payment_attempt_repository::PgPaymentAttemptRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;
use usecase::event::cancel_event::{CancelEventInput, CancelEventUseCase};
use usecase::event::create_event::{CreateEventInput, CreateEventUseCase};
use usecase::event::edit_event::{EditEventInput, EditEventUseCase};
use usecase::event::publish_event::{PublishEventInput, PublishEventUseCase};
use usecase::ticket::purchase_ticket::{
    PurchaseBuyer, PurchaseTicketInput, PurchaseTicketOutput, PurchaseTicketUseCase,
};

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

const CARD: &str = "4000000000000001";

struct App {
    pool: PgPool,
    organizer: Actor,
    create: CreateEventUseCase,
    publish: PublishEventUseCase,
    cancel: CancelEventUseCase,
    edit: EditEventUseCase,
    purchase: PurchaseTicketUseCase,
}

impl App {
    async fn assemble(pool: PgPool) -> Result<Self, AppError> {
        let users = PgUserRepository::new(pool.clone());
        let organizer = User::restore(
            domain::account::UserId::generate(),
            UserName::from_trusted("Organizador".to_owned()),
            Email::from_trusted("organizador@x.com".to_owned()),
            Role::Organizer,
            PasswordHash::from_trusted("$argon2id$stub".to_owned()),
            Utc::now(),
        );
        users.save(&organizer).await?;
        let uow: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
        let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
        let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool.clone()));
        let attempts: Arc<dyn PaymentAttemptRepository> =
            Arc::new(PgPaymentAttemptRepository::new(pool.clone()));
        let gateway: Arc<dyn PaymentGateway> = Arc::new(SimulatedPaymentGateway::new());
        let clock: Arc<dyn ClockGateway> = Arc::new(SystemClockGateway::new());
        Ok(Self {
            organizer: Actor::create(organizer.id(), Role::Organizer),
            create: CreateEventUseCase::new(uow.clone(), events.clone(), clock.clone()),
            publish: PublishEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            ),
            cancel: CancelEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            ),
            edit: EditEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            ),
            purchase: PurchaseTicketUseCase::new(uow, events, tickets, attempts, gateway, clock),
            pool,
        })
    }

    fn details(capacity: f64, price: &str) -> RawEventDetails {
        RawEventDetails::new(
            Some("Show".to_owned()),
            Some((Utc::now() + TimeDelta::days(30)).to_rfc3339()),
            Some("Bar do Centro".to_owned()),
            Some(capacity),
            Some(price.to_owned()),
        )
    }

    /// A draft of the organizer at R$ 100,00.
    async fn draft(&self, capacity: f64) -> TestResult<String> {
        let input = CreateEventInput {
            actor: self.organizer,
            details: Self::details(capacity, "100,00"),
        };
        Ok(self.create.execute(input).await?.event.id)
    }

    async fn publish(&self, event_id: &str) -> TestResult<()> {
        let input = PublishEventInput {
            actor: self.organizer,
            event_id: event_id.to_owned(),
        };
        self.publish.execute(input).await?;
        Ok(())
    }

    async fn cancel(&self, event_id: &str) -> TestResult<()> {
        let input = CancelEventInput {
            actor: self.organizer,
            event_id: event_id.to_owned(),
        };
        self.cancel.execute(input).await?;
        Ok(())
    }

    async fn published(&self, capacity: f64) -> TestResult<String> {
        let id = self.draft(capacity).await?;
        self.publish(&id).await?;
        Ok(id)
    }

    async fn buy(
        &self,
        event_id: &str,
        email: &str,
        card: &str,
    ) -> Result<PurchaseTicketOutput, AppError> {
        self.purchase
            .execute(PurchaseTicketInput {
                event_id: event_id.to_owned(),
                card_number: card.to_owned(),
                buyer: PurchaseBuyer::Partner {
                    buyer_email: email.to_owned(),
                },
            })
            .await
    }

    async fn tickets_of(&self, event_id: &str) -> TestResult<i64> {
        let count = sqlx::query_scalar("SELECT count(*) FROM tickets WHERE event_id = $1")
            .bind(event_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(count)
    }

    async fn count(&self, table: &str) -> TestResult<i64> {
        let count = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&self.pool)
            .await?;
        Ok(count)
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_creates_one_pending_ticket_quickly(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();

    let started = Instant::now();
    let output = app.buy(&event_id, "ana@example.com", CARD).await.unwrap();
    let elapsed = started.elapsed();

    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
    assert_eq!(output.status, "pending");
    assert!(output.ticket_id.starts_with("tkt_"));
    assert_eq!(output.ticket_id.len(), 14);
    assert_eq!(output.code.len(), 8);
    assert_eq!(app.tickets_of(&event_id).await.unwrap(), 1);
    let (status, code, price, channel): (String, String, i64, String) =
        sqlx::query_as("SELECT status, code, price_paid_cents, channel FROM tickets WHERE id = $1")
            .bind(&output.ticket_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), code, price, channel.as_str()),
        ("pending", output.code, 10_000, "partner")
    );
    let wait: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM due_at - created_at)::float8 FROM payment_attempts \
         WHERE ticket_id = $1",
    )
    .bind(&output.ticket_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        wait >= 2.0,
        "the gateway has not answered yet: due in {wait} s"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn storefront_purchase_requires_a_participant(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();
    let participant = User::create(
        UserName::from_trusted("Participante".to_owned()),
        Email::from_trusted("participante@x.com".to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        Utc::now(),
    );
    PgUserRepository::new(pool.clone())
        .save(&participant)
        .await
        .unwrap();
    let by = |actor| PurchaseTicketInput {
        event_id: event_id.clone(),
        card_number: CARD.to_owned(),
        buyer: PurchaseBuyer::Storefront(actor),
    };

    let bought = app
        .purchase
        .execute(by(Actor::create(participant.id(), Role::Participant)))
        .await
        .unwrap();
    let refused = app.purchase.execute(by(app.organizer)).await.unwrap_err();

    assert_eq!(refused.code(), "forbidden");
    assert_eq!(app.tickets_of(&event_id).await.unwrap(), 1);
    let (channel, buyer): (String, Option<uuid::Uuid>) =
        sqlx::query_as("SELECT channel, buyer_user_id FROM tickets WHERE id = $1")
            .bind(&bought.ticket_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(channel, "storefront");
    assert_eq!(buyer, Some(participant.id().as_uuid()));
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_rejects_invalid_card_before_lookup(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();

    for target in [event_id.as_str(), "evt_zzzzzzzzzz"] {
        let err = app.buy(target, "ana@example.com", "123").await.unwrap_err();
        assert_eq!(err.code(), "invalid_request", "{target}");
    }

    assert_eq!(app.count("tickets").await.unwrap(), 0);
    assert_eq!(app.count("payment_attempts").await.unwrap(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_rejects_malformed_partner_email(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();

    let err = app.buy(&event_id, "ana@", CARD).await.unwrap_err();

    assert_eq!(err.code(), "invalid_request");
    assert_eq!(app.count("tickets").await.unwrap(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_on_unavailable_event_creates_nothing(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let draft = app.draft(2.0).await.unwrap();
    let cancelled = app.published(2.0).await.unwrap();
    app.cancel(&cancelled).await.unwrap();

    for target in [
        draft.as_str(),
        cancelled.as_str(),
        "evt_zzzzzzzzzz",
        "not-an-id",
    ] {
        let err = app.buy(target, "ana@example.com", CARD).await.unwrap_err();
        assert_eq!(err.code(), "event_not_available", "{target}");
    }

    assert_eq!(app.tickets_of(&draft).await.unwrap(), 0);
    assert_eq!(app.tickets_of(&cancelled).await.unwrap(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_on_draft_succeeds_after_publish(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let draft = app.draft(2.0).await.unwrap();
    let refused = app.buy(&draft, "ana@example.com", CARD).await.unwrap_err();
    assert_eq!(refused.code(), "event_not_available");

    app.publish(&draft).await.unwrap();
    let output = app.buy(&draft, "ana@example.com", CARD).await.unwrap();

    assert_eq!(output.status, "pending");
    assert_eq!(app.tickets_of(&draft).await.unwrap(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_without_free_seat_is_sold_out(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event_id = app.published(1.0).await.unwrap();
    app.buy(&event_id, "ana@example.com", CARD).await.unwrap();

    let err = app
        .buy(&event_id, "bia@example.com", CARD)
        .await
        .unwrap_err();

    assert_eq!(err.code(), "sold_out");
    assert_eq!(app.tickets_of(&event_id).await.unwrap(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn purchase_never_stores_the_full_card(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event_id = app.published(2.0).await.unwrap();

    app.buy(&event_id, "ana@example.com", CARD).await.unwrap();

    for table in ["tickets", "payment_attempts"] {
        let holding: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} t WHERE t::text LIKE '%' || $1 || '%'"
        ))
        .bind(CARD)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(holding, 0, "{table} holds the full card number");
    }
    let last4: String = sqlx::query_scalar("SELECT card_last4 FROM payment_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(last4, "0001");
}

#[sqlx::test(migrations = "../../migrations")]
async fn price_snapshot_survives_price_change(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event_id = app.published(5.0).await.unwrap();
    let first = app.buy(&event_id, "ana@example.com", CARD).await.unwrap();

    app.edit
        .execute(EditEventInput {
            actor: app.organizer,
            event_id: event_id.clone(),
            details: App::details(5.0, "150,00"),
        })
        .await
        .unwrap();
    let second = app.buy(&event_id, "bia@example.com", CARD).await.unwrap();

    let price = |id: String| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT price_paid_cents FROM tickets WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(price(first.ticket_id).await, 10_000);
    assert_eq!(price(second.ticket_id).await, 15_000);
}
