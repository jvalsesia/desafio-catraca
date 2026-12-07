//! `PgEventRepository` and `PgUnitOfWork` against a real PostgreSQL
//! (`DATABASE_URL`).

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{Email, PasswordHash, User, UserId, UserName, UserRepository};
use domain::event::{
    Capacity, Event, EventDetails, EventId, EventName, EventRepository, EventStatus, Price,
    StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use sqlx::PgPool;

/// PostgreSQL keeps microseconds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

async fn organizer(pool: &PgPool) -> Result<UserId, AppError> {
    let user = User::create(
        UserName::from_trusted("Organizador".to_owned()),
        Email::from_trusted("organizador@x.com".to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        now(),
    );
    PgUserRepository::new(pool.clone()).save(&user).await?;
    Ok(user.id())
}

fn details(name: &str, capacity: i32, cents: i64) -> EventDetails {
    EventDetails::from_trusted(
        EventName::from_trusted(name.to_owned()),
        StartsAt::from_trusted(now() + TimeDelta::days(30)),
        Venue::from_trusted("Bar do Centro".to_owned()),
        Capacity::from_trusted(capacity),
        Price::from_trusted(cents),
    )
}

async fn store(
    uow: &PgUnitOfWork,
    events: &PgEventRepository,
    event: &Event,
) -> Result<(), AppError> {
    let mut tx = uow.begin().await?;
    events.save(tx.as_mut(), event).await?;
    tx.commit().await
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_event_repository_round_trips(pool: PgPool) {
    let owner = organizer(&pool).await.unwrap();
    let uow = PgUnitOfWork::new(pool.clone());
    let events = PgEventRepository::new(pool);
    let mut event = Event::create(owner, details("Show", 2, 10_000), now());

    store(&uow, &events, &event).await.unwrap();
    assert_eq!(
        events.find_by_id(event.id()).await.unwrap(),
        Some(event.clone())
    );

    event.edit(details("Show novo", 10, 15_000), now()).unwrap();
    event.publish(now()).unwrap();
    event.cancel(now()).unwrap();
    store(&uow, &events, &event).await.unwrap();

    let stored = events.find_by_id(event.id()).await.unwrap().unwrap();
    assert_eq!(stored, event);
    assert_eq!(stored.status(), EventStatus::Cancelled);
    assert!(
        events
            .find_by_id(&EventId::generate())
            .await
            .unwrap()
            .is_none()
    );

    let mut tx = uow.begin().await.unwrap();
    events.delete(tx.as_mut(), event.id()).await.unwrap();
    events
        .delete(tx.as_mut(), &EventId::generate())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(events.find_by_id(event.id()).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_uncommitted_transaction_rolls_back(pool: PgPool) {
    let owner = organizer(&pool).await.unwrap();
    let uow = PgUnitOfWork::new(pool.clone());
    let events = PgEventRepository::new(pool);
    let event = Event::create(owner, details("Show", 2, 10_000), now());

    let mut tx = uow.begin().await.unwrap();
    events.save(tx.as_mut(), &event).await.unwrap();
    drop(tx);

    assert!(events.find_by_id(event.id()).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_lock_serializes_two_transactions(pool: PgPool) {
    let owner = organizer(&pool).await.unwrap();
    let uow = Arc::new(PgUnitOfWork::new(pool.clone()));
    let events = Arc::new(PgEventRepository::new(pool));
    let event = Event::create(owner, details("Show", 2, 10_000), now());
    store(&uow, &events, &event).await.unwrap();

    let mut first = uow.begin().await.unwrap();
    let mut locked = events
        .find_by_id_for_update(first.as_mut(), event.id())
        .await
        .unwrap()
        .unwrap();

    let (other_uow, other_events, id) = (uow.clone(), events.clone(), event.id().clone());
    let mut second = tokio::spawn(async move {
        let mut tx = other_uow.begin().await.unwrap();
        other_events
            .find_by_id_for_update(tx.as_mut(), &id)
            .await
            .unwrap()
            .unwrap()
            .status()
    });
    let waited = tokio::time::timeout(Duration::from_millis(500), &mut second).await;
    assert!(waited.is_err(), "the second transaction must wait");

    locked.publish(now()).unwrap();
    events.save(first.as_mut(), &locked).await.unwrap();
    first.commit().await.unwrap();

    // It now reads what the first one committed.
    assert_eq!(second.await.unwrap(), EventStatus::Published);
}
