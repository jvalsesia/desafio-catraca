//! Concurrent transitions of one event, through the real use cases over
//! PostgreSQL: the row lock lets exactly one of them win.

use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use domain::account::{
    Actor, ClockGateway, Email, PasswordHash, Role, User, UserName, UserRepository,
};
use domain::event::{EventRepository, RawEventDetails};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::TicketRepository;
use infra::gateway::system_clock_gateway::SystemClockGateway;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;
use usecase::event::cancel_event::{CancelEventInput, CancelEventUseCase};
use usecase::event::create_event::{CreateEventInput, CreateEventUseCase};
use usecase::event::publish_event::{PublishEventInput, PublishEventUseCase};

/// Enough fresh events for an unlocked read to let both through at least once.
const ROUNDS: usize = 10;

struct App {
    create: CreateEventUseCase,
    publish: Arc<PublishEventUseCase>,
    cancel: Arc<CancelEventUseCase>,
    organizer: Actor,
}

impl App {
    async fn assemble(pool: PgPool) -> Result<Self, AppError> {
        let user = User::create(
            UserName::from_trusted("Organizador".to_owned()),
            Email::from_trusted("organizador@x.com".to_owned()),
            PasswordHash::from_trusted("$argon2id$stub".to_owned()),
            Utc::now(),
        );
        PgUserRepository::new(pool.clone()).save(&user).await?;
        let uow: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
        let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
        let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool));
        let clock: Arc<dyn ClockGateway> = Arc::new(SystemClockGateway::new());
        Ok(Self {
            create: CreateEventUseCase::new(uow.clone(), events.clone(), clock.clone()),
            publish: Arc::new(PublishEventUseCase::new(
                uow.clone(),
                events.clone(),
                tickets.clone(),
                clock.clone(),
            )),
            cancel: Arc::new(CancelEventUseCase::new(uow, events, tickets, clock)),
            organizer: Actor::create(user.id(), Role::Organizer),
        })
    }

    async fn draft(&self) -> Result<String, AppError> {
        let starts_at = (Utc::now() + TimeDelta::days(30)).to_rfc3339();
        let details = RawEventDetails::new(
            Some("Show".to_owned()),
            Some(starts_at),
            Some("Bar do Centro".to_owned()),
            Some(2.0),
            Some("100".to_owned()),
        );
        let input = CreateEventInput {
            actor: self.organizer,
            details,
        };
        Ok(self.create.execute(input).await?.event.id)
    }

    async fn publish_twice(&self, id: &str) -> Vec<Result<(), &'static str>> {
        let one = || {
            let publish = self.publish.clone();
            let input = PublishEventInput {
                actor: self.organizer,
                event_id: id.to_owned(),
            };
            tokio::spawn(async move {
                let result = publish.execute(input).await;
                result.map(|_| ()).map_err(|err| err.code())
            })
        };
        outcomes(one(), one()).await
    }

    async fn cancel_twice(&self, id: &str) -> Vec<Result<(), &'static str>> {
        let one = || {
            let cancel = self.cancel.clone();
            let input = CancelEventInput {
                actor: self.organizer,
                event_id: id.to_owned(),
            };
            tokio::spawn(async move {
                let result = cancel.execute(input).await;
                result.map(|_| ()).map_err(|err| err.code())
            })
        };
        outcomes(one(), one()).await
    }
}

/// Both results, the success first.
async fn outcomes(
    first: tokio::task::JoinHandle<Result<(), &'static str>>,
    second: tokio::task::JoinHandle<Result<(), &'static str>>,
) -> Vec<Result<(), &'static str>> {
    let mut results: Vec<_> = [first.await, second.await]
        .into_iter()
        .map(|joined| joined.unwrap_or(Err("task_panicked")))
        .collect();
    results.sort();
    results
}

#[sqlx::test(migrations = "../../migrations")]
async fn concurrent_publish_has_one_winner(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();

    for _ in 0..ROUNDS {
        let id = app.draft().await.unwrap();

        let results = app.publish_twice(&id).await;

        assert_eq!(results, [Ok(()), Err("event_already_published")]);
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn concurrent_cancel_has_one_winner(pool: PgPool) {
    let app = App::assemble(pool).await.unwrap();

    for _ in 0..ROUNDS {
        let id = app.draft().await.unwrap();
        app.publish
            .execute(PublishEventInput {
                actor: app.organizer,
                event_id: id.clone(),
            })
            .await
            .unwrap();

        let results = app.cancel_twice(&id).await;

        assert_eq!(results, [Ok(()), Err("event_cancelled")]);
    }
}
