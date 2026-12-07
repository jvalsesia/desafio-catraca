//! `PgStorefrontQueries` against a real PostgreSQL (`DATABASE_URL`).

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{Email, PasswordHash, User, UserId, UserName, UserRepository};
use domain::event::{
    Capacity, Event, EventDetails, EventId, EventName, EventRepository, Price, StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::storefront::StorefrontQueries;
use domain::ticket::{Buyer, OccupiedSeats, Ticket, TicketRepository, TicketStatus};
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::queries::storefront::pg_storefront_queries::PgStorefrontQueries;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;

/// PostgreSQL keeps microseconds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

async fn user(pool: &PgPool, email: &str) -> Result<UserId, AppError> {
    let user = User::create(
        UserName::from_trusted("Pessoa".to_owned()),
        Email::from_trusted(email.to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        now(),
    );
    PgUserRepository::new(pool.clone()).save(&user).await?;
    Ok(user.id())
}

/// An event owned by `owner`, a draft until `publish`.
fn event(owner: UserId, name: &str, starts_in_days: i64, created: DateTime<Utc>) -> Event {
    let details = EventDetails::from_trusted(
        EventName::from_trusted(name.to_owned()),
        StartsAt::from_trusted(now() + TimeDelta::days(starts_in_days)),
        Venue::from_trusted("Bar do Centro".to_owned()),
        Capacity::from_trusted(5),
        Price::from_trusted(10_000),
    );
    Event::create(owner, details, created)
}

fn published(owner: UserId, name: &str, starts_in_days: i64) -> Result<Event, AppError> {
    let mut event = event(owner, name, starts_in_days, now());
    event.publish(now())?;
    Ok(event)
}

async fn store_events(pool: &PgPool, events: &[Event]) -> Result<(), AppError> {
    let uow = PgUnitOfWork::new(pool.clone());
    let repository = PgEventRepository::new(pool.clone());
    let mut tx = uow.begin().await?;
    for event in events {
        repository.save(tx.as_mut(), event).await?;
    }
    tx.commit().await
}

/// A ticket of `event` in `status`, created `minutes_ago` minutes ago.
fn ticket(
    event: &Event,
    buyer: Buyer,
    status: TicketStatus,
    minutes_ago: i64,
) -> Result<Ticket, AppError> {
    let created = now() - TimeDelta::minutes(minutes_ago);
    let ticket = Ticket::create(event, &OccupiedSeats::none(), buyer, created)?;
    Ok(Ticket::restore(
        ticket.id().clone(),
        ticket.code().clone(),
        status,
        ticket.purchase().clone(),
        None,
    ))
}

async fn store_tickets(pool: &PgPool, tickets: &[Ticket]) -> Result<(), AppError> {
    let uow = PgUnitOfWork::new(pool.clone());
    let repository = PgTicketRepository::new(pool.clone());
    let mut tx = uow.begin().await?;
    for ticket in tickets {
        repository.save(tx.as_mut(), ticket).await?;
    }
    tx.commit().await
}

#[sqlx::test(migrations = "../../migrations")]
async fn storefront_lists_only_published_events_in_start_order(pool: PgPool) {
    let owner = user(&pool, "organizador@x.com").await.unwrap();
    let draft = event(owner, "Rascunho", 1, now());
    let mut cancelled = published(owner, "Cancelado", 2).unwrap();
    cancelled.cancel(now()).unwrap();
    // The one that starts later is created first, so the order cannot come
    // from the creation time.
    let mut later = event(owner, "Depois", 20, now() - TimeDelta::hours(2));
    later.publish(now()).unwrap();
    let mut sooner = event(owner, "Antes", 10, now() - TimeDelta::hours(1));
    sooner.publish(now()).unwrap();
    store_events(&pool, &[draft, cancelled, later, sooner])
        .await
        .unwrap();
    let queries = PgStorefrontQueries::new(pool);

    let views = queries.list_published().await.unwrap();

    let names: Vec<&str> = views.iter().map(|view| view.name.as_str()).collect();
    assert_eq!(names, ["Antes", "Depois"]);
    let first = &views[0];
    assert_eq!(first.venue, "Bar do Centro");
    assert_eq!((first.capacity.value(), first.price_cents), (5, 10_000));
    assert_eq!(first.occupied.value(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn storefront_counts_pending_and_confirmed_as_occupied(pool: PgPool) {
    let owner = user(&pool, "organizador@x.com").await.unwrap();
    let buyer = user(&pool, "ana@x.com").await.unwrap();
    let on_sale = published(owner, "Show", 10).unwrap();
    store_events(&pool, std::slice::from_ref(&on_sale))
        .await
        .unwrap();
    let statuses = [
        TicketStatus::Pending,
        TicketStatus::Confirmed,
        TicketStatus::Declined,
        TicketStatus::Cancelled,
        TicketStatus::Refunded,
    ];
    let tickets: Vec<Ticket> = statuses
        .into_iter()
        .map(|status| ticket(&on_sale, Buyer::Participant(buyer), status, 1).unwrap())
        .collect();
    store_tickets(&pool, &tickets).await.unwrap();
    let queries = PgStorefrontQueries::new(pool);

    let listed = queries.list_published().await.unwrap();
    let found = queries.find_published(on_sale.id()).await.unwrap().unwrap();

    assert_eq!(listed[0].occupied.value(), 2);
    assert_eq!(found.occupied.value(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn storefront_find_published_hides_other_statuses(pool: PgPool) {
    let owner = user(&pool, "organizador@x.com").await.unwrap();
    let draft = event(owner, "Rascunho", 1, now());
    let mut cancelled = published(owner, "Cancelado", 2).unwrap();
    cancelled.cancel(now()).unwrap();
    let on_sale = published(owner, "Show", 3).unwrap();
    store_events(&pool, &[draft.clone(), cancelled.clone(), on_sale.clone()])
        .await
        .unwrap();
    let queries = PgStorefrontQueries::new(pool);

    for id in [draft.id(), cancelled.id(), &EventId::generate()] {
        assert!(queries.find_published(id).await.unwrap().is_none());
    }
    let view = queries.find_published(on_sale.id()).await.unwrap().unwrap();
    assert_eq!(view.id, *on_sale.id());
    assert_eq!(view.name, "Show");
    assert_eq!(view.starts_at, on_sale.starts_at().instant());
}

#[sqlx::test(migrations = "../../migrations")]
async fn storefront_tickets_are_the_buyers_storefront_tickets_newest_first(pool: PgPool) {
    let owner = user(&pool, "organizador@x.com").await.unwrap();
    let me = user(&pool, "ana@x.com").await.unwrap();
    let other = user(&pool, "bia@x.com").await.unwrap();
    let on_sale = published(owner, "Show", 10).unwrap();
    store_events(&pool, std::slice::from_ref(&on_sale))
        .await
        .unwrap();
    let oldest = ticket(
        &on_sale,
        Buyer::Participant(me),
        TicketStatus::Confirmed,
        30,
    )
    .unwrap();
    let middle = ticket(&on_sale, Buyer::Participant(me), TicketStatus::Declined, 20).unwrap();
    let newest = ticket(&on_sale, Buyer::Participant(me), TicketStatus::Pending, 10).unwrap();
    let others = ticket(
        &on_sale,
        Buyer::Participant(other),
        TicketStatus::Pending,
        5,
    )
    .unwrap();
    // A partner ticket whose e-mail is the buyer's: only the user id counts.
    let partner = ticket(
        &on_sale,
        Buyer::Partner(Email::create("ana@x.com").unwrap()),
        TicketStatus::Pending,
        1,
    )
    .unwrap();
    store_tickets(
        &pool,
        &[
            middle.clone(),
            others,
            newest.clone(),
            partner,
            oldest.clone(),
        ],
    )
    .await
    .unwrap();
    let queries = PgStorefrontQueries::new(pool);

    let views = queries.list_tickets_of(me).await.unwrap();

    let ids: Vec<_> = views.iter().map(|view| view.id.clone()).collect();
    assert_eq!(
        ids,
        [
            newest.id().clone(),
            middle.id().clone(),
            oldest.id().clone()
        ]
    );
    assert!(
        views
            .windows(2)
            .all(|pair| pair[0].created_at > pair[1].created_at)
    );
    let first = &views[0];
    assert_eq!(first.code, *newest.code());
    assert_eq!(first.status, TicketStatus::Pending);
    assert_eq!(first.event_id, *on_sale.id());
    assert_eq!(first.event_name, "Show");
    assert_eq!(first.event_venue, "Bar do Centro");
    assert_eq!(first.event_starts_at, on_sale.starts_at().instant());
}
