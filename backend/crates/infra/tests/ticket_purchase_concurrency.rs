//! R07 and R03 under concurrency: the real use cases over PostgreSQL, with
//! purchases and capacity edits racing on the same event row.

use std::sync::Arc;
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use domain::account::{
    Actor, ClockGateway, Email, PasswordHash, Role, User, UserId, UserName, UserRepository,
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
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use usecase::event::create_event::{CreateEventInput, CreateEventUseCase};
use usecase::event::edit_event::{EditEventInput, EditEventUseCase};
use usecase::event::publish_event::{PublishEventInput, PublishEventUseCase};
use usecase::ticket::purchase_ticket::{PurchaseBuyer, PurchaseTicketInput, PurchaseTicketUseCase};

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

const CARD: &str = "4000000000000001";

struct App {
    pool: PgPool,
    organizer: Actor,
    create: CreateEventUseCase,
    publish: PublishEventUseCase,
    edit: Arc<EditEventUseCase>,
    purchase: Arc<PurchaseTicketUseCase>,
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
            edit: Arc::new(EditEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            )),
            purchase: Arc::new(PurchaseTicketUseCase::new(
                uow, events, tickets, attempts, gateway, clock,
            )),
            pool,
        })
    }

    fn details(capacity: f64) -> RawEventDetails {
        RawEventDetails::new(
            Some("Show".to_owned()),
            Some((Utc::now() + TimeDelta::days(30)).to_rfc3339()),
            Some("Bar do Centro".to_owned()),
            Some(capacity),
            Some("100,00".to_owned()),
        )
    }

    /// A fresh published event.
    async fn published(&self, capacity: f64) -> TestResult<String> {
        let input = CreateEventInput {
            actor: self.organizer,
            details: Self::details(capacity),
        };
        let id = self.create.execute(input).await?.event.id;
        let input = PublishEventInput {
            actor: self.organizer,
            event_id: id.clone(),
        };
        self.publish.execute(input).await?;
        Ok(id)
    }

    fn buy(&self, event_id: &str, email: String) -> tokio::task::JoinHandle<Result<(), AppError>> {
        let purchase = self.purchase.clone();
        let input = PurchaseTicketInput {
            event_id: event_id.to_owned(),
            card_number: CARD.to_owned(),
            buyer: PurchaseBuyer::Partner { buyer_email: email },
        };
        tokio::spawn(async move { purchase.execute(input).await.map(|_| ()) })
    }

    async fn occupied(&self, event_id: &str) -> TestResult<i64> {
        let count = sqlx::query_scalar(
            "SELECT count(*) FROM tickets WHERE event_id = $1 AND status IN ('pending', 'confirmed')",
        )
        .bind(event_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(count)
    }
}

/// A pool for a burst of purchases that all wait on one lock while holding a
/// connection.
async fn big_pool(connect_options: PgConnectOptions) -> TestResult<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(40)
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(connect_options)
        .await?;
    Ok(pool)
}

#[sqlx::test(migrations = "../../migrations")]
async fn thirty_concurrent_purchases_never_exceed_capacity(
    _default_pool: PgPoolOptions,
    connect_options: PgConnectOptions,
) {
    let app = App::assemble(big_pool(connect_options).await.unwrap())
        .await
        .unwrap();

    for round in 0..10 {
        let event_id = app.published(5.0).await.unwrap();

        let buyers: Vec<_> = (0..30)
            .map(|buyer| app.buy(&event_id, format!("buyer{buyer}@example.com")))
            .collect();
        let mut sold = 0;
        let mut sold_out = 0;
        for buyer in buyers {
            match buyer.await.unwrap() {
                Ok(()) => sold += 1,
                Err(err) if err.code() == "sold_out" => sold_out += 1,
                Err(err) => panic!("round {round}: unexpected failure {err}"),
            }
        }

        assert_eq!((sold, sold_out), (5, 25), "round {round}");
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM tickets WHERE event_id = $1")
            .bind(&event_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert_eq!(rows, 5, "round {round}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn capacity_edit_racing_purchases_never_strands_tickets(
    _default_pool: PgPoolOptions,
    connect_options: PgConnectOptions,
) {
    let app = App::assemble(big_pool(connect_options).await.unwrap())
        .await
        .unwrap();

    for round in 0..20 {
        let event_id = app.published(5.0).await.unwrap();
        for buyer in 0..4 {
            app.buy(&event_id, format!("buyer{buyer}@example.com"))
                .await
                .unwrap()
                .unwrap();
        }
        let edit = {
            let edit = app.edit.clone();
            let input = EditEventInput {
                actor: app.organizer,
                event_id: event_id.clone(),
                details: App::details(4.0),
            };
            tokio::spawn(async move { edit.execute(input).await.map(|_| ()) })
        };
        let purchase = app.buy(&event_id, "late@example.com".to_owned());

        let purchase = purchase.await.unwrap();
        let edit = edit.await.unwrap();

        match (purchase, edit) {
            (Ok(()), Err(err)) => {
                assert_eq!(err.fields(), [("capacity", "capacity_below_occupied")]);
                assert_eq!(err.params(), [("occupiedSeats", 5)], "round {round}");
            }
            (Err(err), Ok(())) => assert_eq!(err.code(), "sold_out", "round {round}"),
            (purchase, edit) => {
                panic!("round {round}: {purchase:?} with {edit:?} is not an allowed outcome")
            }
        }
        let capacity: i32 = sqlx::query_scalar("SELECT capacity FROM events WHERE id = $1")
            .bind(&event_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert!(
            app.occupied(&event_id).await.unwrap() <= i64::from(capacity),
            "round {round}: more seats occupied than the capacity"
        );
    }
}
