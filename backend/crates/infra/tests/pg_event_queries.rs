//! `PgEventQueries` against a real PostgreSQL (`DATABASE_URL`).

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{Email, PasswordHash, User, UserId, UserName, UserRepository};
use domain::event::{
    Capacity, Event, EventDetails, EventId, EventName, EventQueries, EventRepository, EventStatus,
    Price, StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::pagination::PageInput;
use domain::shared::unit_of_work::UnitOfWork;
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::queries::event::pg_event_queries::PgEventQueries;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use sqlx::PgPool;

/// PostgreSQL keeps microseconds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

async fn organizer(pool: &PgPool, email: &str) -> Result<UserId, AppError> {
    let user = User::create(
        UserName::from_trusted("Organizador".to_owned()),
        Email::from_trusted(email.to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        now(),
    );
    PgUserRepository::new(pool.clone()).save(&user).await?;
    Ok(user.id())
}

fn event(owner: UserId, name: &str, starts_in_days: i64) -> Event {
    let details = EventDetails::from_trusted(
        EventName::from_trusted(name.to_owned()),
        StartsAt::from_trusted(now() + TimeDelta::days(starts_in_days)),
        Venue::from_trusted("Bar do Centro".to_owned()),
        Capacity::from_trusted(2),
        Price::from_trusted(10_000),
    );
    Event::create(owner, details, now())
}

async fn store(pool: &PgPool, events: &[Event]) -> Result<(), AppError> {
    let uow = PgUnitOfWork::new(pool.clone());
    let repository = PgEventRepository::new(pool.clone());
    let mut tx = uow.begin().await?;
    for event in events {
        repository.save(tx.as_mut(), event).await?;
    }
    tx.commit().await
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_event_queries_paginate_and_filter_owner(pool: PgPool) {
    let a = organizer(&pool, "a@x.com").await.unwrap();
    let b = organizer(&pool, "b@x.com").await.unwrap();
    // Stored latest first, so the order cannot come from the insertion.
    let mut events: Vec<Event> = (1..=120)
        .rev()
        .map(|day| event(a, &format!("Show {day:03}"), day))
        .collect();
    events.push(event(b, "Show de B", 1));
    store(&pool, &events).await.unwrap();
    let queries = PgEventQueries::new(pool);

    let first = queries
        .list_owned(a, &PageInput::new(Some(1), Some(100)))
        .await
        .unwrap();
    let second = queries
        .list_owned(a, &PageInput::new(Some(2), Some(100)))
        .await
        .unwrap();
    let beyond = queries
        .list_owned(a, &PageInput::new(Some(3), Some(100)))
        .await
        .unwrap();

    assert_eq!((first.items.len(), second.items.len()), (100, 20));
    assert_eq!((first.total, second.total, beyond.total), (120, 120, 120));
    assert!(beyond.items.is_empty());
    let names: Vec<&str> = first
        .items
        .iter()
        .chain(&second.items)
        .map(|item| item.name.as_str())
        .collect();
    let expected: Vec<String> = (1..=120).map(|day| format!("Show {day:03}")).collect();
    assert_eq!(names, expected);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_event_queries_find_by_id_with_its_owner(pool: PgPool) {
    let a = organizer(&pool, "a@x.com").await.unwrap();
    let stored = event(a, "Show", 30);
    store(&pool, std::slice::from_ref(&stored)).await.unwrap();
    let queries = PgEventQueries::new(pool);

    let view = queries.find_by_id(stored.id()).await.unwrap().unwrap();

    assert_eq!(view.id, *stored.id());
    assert_eq!(view.owner_id, a);
    assert_eq!(view.name, "Show");
    assert_eq!(view.starts_at, stored.starts_at().instant());
    assert_eq!(view.venue, "Bar do Centro");
    assert_eq!((view.capacity, view.price_cents), (2, 10_000));
    assert_eq!(view.status, EventStatus::Draft);
    assert_eq!(view.created_at, stored.created_at());
    assert_eq!(view.cancelled_at, None);
    assert!(
        queries
            .find_by_id(&EventId::generate())
            .await
            .unwrap()
            .is_none()
    );
}
