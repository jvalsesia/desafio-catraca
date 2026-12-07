//! The check-in marking F07 builds on: `find_by_code_for_update`,
//! `Ticket::check_in` and `save`, under the ticket's row lock, over
//! PostgreSQL.

use std::sync::Arc;

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{Email, PasswordHash, User, UserName, UserRepository};
use domain::event::{
    Capacity, Event, EventDetails, EventName, EventRepository, Price, StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{
    Buyer, Purchase, Ticket, TicketCode, TicketId, TicketRepository, TicketStatus,
};
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;

fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

struct App {
    pool: PgPool,
    uow: Arc<PgUnitOfWork>,
    tickets: Arc<PgTicketRepository>,
    event: Event,
}

impl App {
    async fn assemble(pool: PgPool) -> Result<Self, AppError> {
        let owner = User::create(
            UserName::from_trusted("Organizador".to_owned()),
            Email::from_trusted("organizador@x.com".to_owned()),
            PasswordHash::from_trusted("$argon2id$stub".to_owned()),
            now(),
        );
        PgUserRepository::new(pool.clone()).save(&owner).await?;
        let details = EventDetails::from_trusted(
            EventName::from_trusted("Show".to_owned()),
            StartsAt::from_trusted(now() + TimeDelta::days(30)),
            Venue::from_trusted("Bar do Centro".to_owned()),
            Capacity::from_trusted(5),
            Price::from_trusted(10_000),
        );
        let mut event = Event::create(owner.id(), details, now());
        event.publish(now())?;
        let uow = Arc::new(PgUnitOfWork::new(pool.clone()));
        let mut tx = uow.begin().await?;
        PgEventRepository::new(pool.clone())
            .save(tx.as_mut(), &event)
            .await?;
        tx.commit().await?;
        Ok(Self {
            tickets: Arc::new(PgTicketRepository::new(pool.clone())),
            uow,
            event,
            pool,
        })
    }

    /// Stores a ticket of the event in `status`; returns its code.
    async fn ticket(&self, status: TicketStatus) -> Result<TicketCode, AppError> {
        let purchase = Purchase::create(
            self.event.id().clone(),
            Buyer::Partner(Email::create("contrato@example.com")?),
            Price::from_trusted(10_000),
            now(),
        );
        let code = TicketCode::generate();
        let ticket = Ticket::restore(TicketId::generate(), code.clone(), status, purchase, None);
        let mut tx = self.uow.begin().await?;
        self.tickets.save(tx.as_mut(), &ticket).await?;
        tx.commit().await?;
        Ok(code)
    }

    async fn checked_in(&self, code: &TicketCode) -> Result<(bool, bool), sqlx::Error> {
        sqlx::query_as("SELECT checked_in, checked_in_at IS NOT NULL FROM tickets WHERE code = $1")
            .bind(code.as_str())
            .fetch_one(&self.pool)
            .await
    }
}

/// The marking as F07 will run it: lock the ticket by its code, mark it, save.
async fn mark(
    uow: Arc<PgUnitOfWork>,
    tickets: Arc<PgTicketRepository>,
    code: TicketCode,
) -> Result<(), AppError> {
    let mut tx = uow.begin().await?;
    let mut ticket = tickets
        .find_by_code_for_update(tx.as_mut(), &code)
        .await?
        .ok_or_else(|| AppError::not_found("no such ticket"))?;
    ticket.check_in(now())?;
    tickets.save(tx.as_mut(), &ticket).await?;
    tx.commit().await
}

#[sqlx::test(migrations = "../../migrations")]
async fn concurrent_check_in_marks_once(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();

    for round in 0..20 {
        let code = app.ticket(TicketStatus::Confirmed).await.unwrap();
        assert_eq!(app.checked_in(&code).await.unwrap(), (false, false));

        let one = tokio::spawn(mark(app.uow.clone(), app.tickets.clone(), code.clone()));
        let other = tokio::spawn(mark(app.uow.clone(), app.tickets.clone(), code.clone()));
        let mut results: Vec<_> = [one.await.unwrap(), other.await.unwrap()]
            .into_iter()
            .map(|result| result.map_err(|err| err.code()))
            .collect();
        results.sort();

        assert_eq!(
            results,
            [Ok(()), Err("ticket_already_checked_in")],
            "round {round}"
        );
        assert_eq!(
            app.checked_in(&code).await.unwrap(),
            (true, true),
            "round {round}"
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn check_in_requires_confirmed_ticket(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();

    for status in [
        TicketStatus::Pending,
        TicketStatus::Declined,
        TicketStatus::Cancelled,
        TicketStatus::Refunded,
    ] {
        let code = app.ticket(status).await.unwrap();

        let result = mark(app.uow.clone(), app.tickets.clone(), code.clone()).await;

        let err = result.unwrap_err();
        assert_eq!(err.code(), "ticket_not_confirmed", "{status:?}");
        assert_eq!(
            app.checked_in(&code).await.unwrap(),
            (false, false),
            "{status:?}"
        );
    }
}
