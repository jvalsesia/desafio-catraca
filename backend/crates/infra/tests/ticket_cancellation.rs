//! R11: cancelling an event settles its tickets in the same transaction, through
//! the real use case over PostgreSQL.

use std::sync::Arc;

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{
    Actor, ClockGateway, Email, PasswordHash, Role, User, UserId, UserName, UserRepository,
};
use domain::event::{
    Capacity, Event, EventDetails, EventName, EventRepository, Price, StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{
    Buyer, Purchase, Ticket, TicketCode, TicketError, TicketId, TicketRepository, TicketStatus,
};
use infra::gateway::system_clock_gateway::SystemClockGateway;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;
use usecase::event::cancel_event::{CancelEventInput, CancelEventUseCase};

fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

struct App {
    pool: PgPool,
    organizer: Actor,
    cancel: CancelEventUseCase,
}

impl App {
    async fn assemble(pool: PgPool) -> Result<Self, AppError> {
        let organizer = User::restore(
            UserId::generate(),
            UserName::from_trusted("Organizador".to_owned()),
            Email::from_trusted("organizador@x.com".to_owned()),
            Role::Organizer,
            PasswordHash::from_trusted("$argon2id$stub".to_owned()),
            now(),
        );
        PgUserRepository::new(pool.clone()).save(&organizer).await?;
        let uow: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
        let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
        let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool.clone()));
        let clock: Arc<dyn ClockGateway> = Arc::new(SystemClockGateway::new());
        Ok(Self {
            organizer: Actor::create(organizer.id(), Role::Organizer),
            cancel: CancelEventUseCase::new(uow, events, tickets, clock),
            pool,
        })
    }

    /// A published event of the organizer with capacity 5.
    async fn published(&self) -> Result<Event, AppError> {
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(now() + TimeDelta::days(30)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(5),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(self.organizer.user_id(), details, now());
        event.publish(now())?;
        let uow = PgUnitOfWork::new(self.pool.clone());
        let mut tx = uow.begin().await?;
        PgEventRepository::new(self.pool.clone())
            .save(tx.as_mut(), &event)
            .await?;
        tx.commit().await?;
        Ok(event)
    }

    /// Stores a ticket of `event` in `status`.
    async fn ticket(&self, event: &Event, status: TicketStatus) -> Result<TicketId, AppError> {
        let purchase = Purchase::create(
            event.id().clone(),
            Buyer::Partner(Email::create("contrato@example.com")?),
            Price::from_trusted(10_000),
            now(),
        );
        let id = TicketId::generate();
        let ticket = Ticket::restore(id.clone(), TicketCode::generate(), status, purchase, None);
        let uow = PgUnitOfWork::new(self.pool.clone());
        let mut tx = uow.begin().await?;
        PgTicketRepository::new(self.pool.clone())
            .save(tx.as_mut(), &ticket)
            .await
            .map_err(|err| {
                if TicketError::is_code_taken(&err) {
                    AppError::internal("code collision in a test")
                } else {
                    err
                }
            })?;
        tx.commit().await?;
        Ok(id)
    }

    async fn status(&self, id: &TicketId) -> Result<String, sqlx::Error> {
        sqlx::query_scalar("SELECT status FROM tickets WHERE id = $1")
            .bind(id.as_str())
            .fetch_one(&self.pool)
            .await
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn cancellation_settles_every_ticket_in_one_transaction(pool: PgPool) {
    let app = App::assemble(pool.clone()).await.unwrap();
    let event = app.published().await.unwrap();
    let other = app.published().await.unwrap();
    let confirmed = app.ticket(&event, TicketStatus::Confirmed).await.unwrap();
    let pending = app.ticket(&event, TicketStatus::Pending).await.unwrap();
    let declined = app.ticket(&event, TicketStatus::Declined).await.unwrap();
    let untouched = app.ticket(&other, TicketStatus::Confirmed).await.unwrap();

    let output = app
        .cancel
        .execute(CancelEventInput {
            actor: app.organizer,
            event_id: event.id().to_string(),
        })
        .await
        .unwrap()
        .event;

    assert_eq!(app.status(&confirmed).await.unwrap(), "refunded");
    assert_eq!(app.status(&pending).await.unwrap(), "cancelled");
    assert_eq!(app.status(&declined).await.unwrap(), "declined");
    assert_eq!(
        app.status(&untouched).await.unwrap(),
        "confirmed",
        "another event"
    );
    assert_eq!(output.status, "cancelled");
    assert_eq!((output.occupied_seats, output.available_seats), (0, 0));
    let stored: String = sqlx::query_scalar("SELECT status FROM events WHERE id = $1")
        .bind(event.id().as_str())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, "cancelled");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_rejected_cancellation_leaves_the_tickets_alone(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();
    let event = app.published().await.unwrap();
    let pending = app.ticket(&event, TicketStatus::Pending).await.unwrap();
    // Another organizer cannot cancel it: the event is hidden and nothing moves.
    let stranger = Actor::create(UserId::generate(), Role::Organizer);

    let err = app
        .cancel
        .execute(CancelEventInput {
            actor: stranger,
            event_id: event.id().to_string(),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code(), "event_not_found");
    assert_eq!(app.status(&pending).await.unwrap(), "pending");
}
