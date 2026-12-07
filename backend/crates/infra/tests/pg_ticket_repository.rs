//! `PgTicketRepository`, `PgPaymentAttemptRepository` and `PgTicketQueries`
//! against a real PostgreSQL (`DATABASE_URL`).

use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use domain::account::{Email, PasswordHash, User, UserId, UserName, UserRepository};
use domain::event::{
    Capacity, Event, EventDetails, EventId, EventName, EventRepository, Price, StartsAt, Venue,
};
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::UnitOfWork;
use domain::ticket::{
    Buyer, CardLast4, OccupiedSeats, PaymentAttempt, PaymentAttemptRepository, PaymentDecision,
    PaymentOutcome, SalesChannel, ScheduledPayment, Ticket, TicketCode, TicketError, TicketQueries,
    TicketRepository, TicketStatus,
};
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::queries::ticket::pg_ticket_queries::PgTicketQueries;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_payment_attempt_repository::PgPaymentAttemptRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use sqlx::PgPool;

/// PostgreSQL keeps microseconds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

async fn participant(pool: &PgPool, email: &str) -> Result<UserId, AppError> {
    let user = User::create(
        UserName::from_trusted("Participante".to_owned()),
        Email::from_trusted(email.to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        now(),
    );
    PgUserRepository::new(pool.clone()).save(&user).await?;
    Ok(user.id())
}

/// A published event with capacity 5 and price R$ 100,00.
async fn published_event(pool: &PgPool, owner: UserId) -> Result<Event, AppError> {
    let details = EventDetails::from_trusted(
        EventName::from_trusted("Show".to_owned()),
        StartsAt::from_trusted(now() + TimeDelta::days(30)),
        Venue::from_trusted("Bar do Centro".to_owned()),
        Capacity::from_trusted(5),
        Price::from_trusted(10_000),
    );
    let mut event = Event::create(owner, details, now());
    event.publish(now())?;
    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await?;
    PgEventRepository::new(pool.clone())
        .save(tx.as_mut(), &event)
        .await?;
    tx.commit().await?;
    Ok(event)
}

fn ticket_for(event: &Event, buyer: Buyer) -> Result<Ticket, AppError> {
    Ok(Ticket::create(event, &OccupiedSeats::none(), buyer, now())?)
}

fn partner() -> Result<Buyer, AppError> {
    Ok(Buyer::Partner(Email::create("ana@example.com")?))
}

async fn store(pool: &PgPool, ticket: &Ticket) -> Result<(), AppError> {
    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await?;
    PgTicketRepository::new(pool.clone())
        .save(tx.as_mut(), ticket)
        .await?;
    tx.commit().await
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_ticket_repository_round_trips(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let buyer_id = participant(&pool, "ana@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let tickets = PgTicketRepository::new(pool.clone());
    let mut storefront = ticket_for(&event, Buyer::Participant(buyer_id)).unwrap();
    let by_partner = ticket_for(&event, partner().unwrap()).unwrap();

    store(&pool, &storefront).await.unwrap();
    store(&pool, &by_partner).await.unwrap();
    assert_eq!(
        tickets.find_by_id(storefront.id()).await.unwrap(),
        Some(storefront.clone())
    );
    assert_eq!(
        tickets.find_by_id(by_partner.id()).await.unwrap(),
        Some(by_partner.clone())
    );

    storefront.apply_payment(PaymentDecision::Approve);
    storefront.check_in(now()).unwrap();
    store(&pool, &storefront).await.unwrap();
    assert_eq!(
        tickets.find_by_id(storefront.id()).await.unwrap(),
        Some(storefront.clone())
    );

    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await.unwrap();
    tickets.delete(tx.as_mut(), storefront.id()).await.unwrap();
    tickets.delete(tx.as_mut(), storefront.id()).await.unwrap();
    tx.commit().await.unwrap();
    assert!(tickets.find_by_id(storefront.id()).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_ticket_locking_reads_find_by_id_and_by_code(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let tickets = PgTicketRepository::new(pool.clone());
    let ticket = ticket_for(&event, partner().unwrap()).unwrap();
    store(&pool, &ticket).await.unwrap();

    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await.unwrap();
    let by_id = tickets
        .find_by_id_for_update(tx.as_mut(), ticket.id())
        .await
        .unwrap();
    let by_code = tickets
        .find_by_code_for_update(tx.as_mut(), ticket.code())
        .await
        .unwrap();
    let unknown = tickets
        .find_by_code_for_update(tx.as_mut(), &TicketCode::create("ABCDEFGH").unwrap())
        .await
        .unwrap();

    assert_eq!(by_id, Some(ticket.clone()));
    assert_eq!(by_code, Some(ticket));
    assert_eq!(unknown, None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_occupied_seats_and_active_tickets_follow_the_status(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let other_event = published_event(&pool, owner).await.unwrap();
    let tickets = PgTicketRepository::new(pool.clone());
    let queries = PgTicketQueries::new(pool.clone());
    let mut seats = Vec::new();
    for status in [
        TicketStatus::Pending,
        TicketStatus::Confirmed,
        TicketStatus::Declined,
        TicketStatus::Cancelled,
        TicketStatus::Refunded,
    ] {
        let mut ticket = ticket_for(&event, partner().unwrap()).unwrap();
        match status {
            TicketStatus::Confirmed => {
                ticket.apply_payment(PaymentDecision::Approve);
            }
            TicketStatus::Declined => {
                ticket.apply_payment(PaymentDecision::Decline);
            }
            TicketStatus::Cancelled => {
                ticket.settle_for_cancelled_event();
            }
            TicketStatus::Refunded => {
                ticket.apply_payment(PaymentDecision::Approve);
                ticket.settle_for_cancelled_event();
            }
            TicketStatus::Pending => {}
        }
        assert_eq!(ticket.status(), status);
        store(&pool, &ticket).await.unwrap();
        if ticket.occupies_seat() {
            seats.push(ticket.id().as_str().to_owned());
        }
    }
    store(
        &pool,
        &ticket_for(&other_event, partner().unwrap()).unwrap(),
    )
    .await
    .unwrap();

    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await.unwrap();
    let occupied = tickets
        .occupied_seats(tx.as_mut(), event.id())
        .await
        .unwrap();
    let active = tickets
        .find_active_for_update(tx.as_mut(), event.id())
        .await
        .unwrap();
    drop(tx);

    assert_eq!(occupied.value(), 2);
    assert_eq!(queries.occupied_seats(event.id()).await.unwrap().value(), 2);
    assert_eq!(
        queries
            .occupied_seats(&EventId::generate())
            .await
            .unwrap()
            .value(),
        0
    );
    seats.sort();
    let active_ids: Vec<_> = active.iter().map(|t| t.id().as_str().to_owned()).collect();
    assert_eq!(active_ids, seats, "active tickets come in id order");
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_ticket_queries_find_by_id_reads_the_view(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let buyer_id = participant(&pool, "ana@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let queries = PgTicketQueries::new(pool.clone());
    let storefront = ticket_for(&event, Buyer::Participant(buyer_id)).unwrap();
    let by_partner = ticket_for(&event, partner().unwrap()).unwrap();
    store(&pool, &storefront).await.unwrap();
    store(&pool, &by_partner).await.unwrap();

    let view = queries.find_by_id(storefront.id()).await.unwrap().unwrap();
    assert_eq!(&view.id, storefront.id());
    assert_eq!(&view.code, storefront.code());
    assert_eq!(&view.event_id, event.id());
    assert_eq!(view.status, TicketStatus::Pending);
    assert!(!view.checked_in);
    assert_eq!(view.checked_in_at, None);
    assert_eq!(view.price_paid_cents, 10_000);
    assert_eq!(view.channel, SalesChannel::Storefront);
    assert_eq!(view.buyer_user_id, Some(buyer_id));
    assert_eq!(view.buyer_email, None);

    let view = queries.find_by_id(by_partner.id()).await.unwrap().unwrap();
    assert_eq!(view.channel, SalesChannel::Partner);
    assert_eq!(view.buyer_user_id, None);
    assert_eq!(view.buyer_email.as_deref(), Some("ana@example.com"));

    assert!(
        queries
            .find_by_id(&ticket_for(&event, partner().unwrap()).unwrap().id().clone())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn ticket_save_reports_code_taken_without_aborting(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let tickets = PgTicketRepository::new(pool.clone());
    let first = ticket_for(&event, partner().unwrap()).unwrap();
    store(&pool, &first).await.unwrap();
    let mut second = ticket_for(&event, partner().unwrap()).unwrap();
    // The same code as `first`, as if the generator had drawn it again.
    let clash = Ticket::restore(
        second.id().clone(),
        first.code().clone(),
        TicketStatus::Pending,
        second.purchase().clone(),
        None,
    );

    let uow = PgUnitOfWork::new(pool.clone());
    let mut tx = uow.begin().await.unwrap();
    let err = tickets.save(tx.as_mut(), &clash).await.unwrap_err();
    assert!(TicketError::is_code_taken(&err), "{err}");

    // The transaction is still usable: a new code is accepted in it.
    second.reissue_code();
    tickets.save(tx.as_mut(), &second).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(tickets.find_by_id(second.id()).await.unwrap(), Some(second));
}

#[sqlx::test(migrations = "../../migrations")]
async fn ticket_code_is_unique_across_events(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let first = published_event(&pool, owner).await.unwrap();
    let second = published_event(&pool, owner).await.unwrap();
    let ticket = ticket_for(&first, partner().unwrap()).unwrap();
    store(&pool, &ticket).await.unwrap();

    let err = insert_raw(&pool, second.id(), ticket.code().as_str())
        .await
        .unwrap_err();

    assert_eq!(constraint_of(&err), "tickets_code_key");
}

#[sqlx::test(migrations = "../../migrations")]
async fn ticket_code_format_is_enforced(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();

    for code in ["ABCDEFGI", "ABCDEFG0", "abcdefgh", "ABCDEFG", "ABCDEFGHJ"] {
        let err = insert_raw(&pool, event.id(), code).await.unwrap_err();
        assert_eq!(constraint_of(&err), "tickets_code_format_check", "{code}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn ticket_buyer_and_check_in_constraints_hold(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let statements = [
        // Partner channel without an e-mail.
        (
            "tickets_channel_buyer_check",
            "'partner', NULL::text, false, NULL::timestamptz, 'pending'",
        ),
        // Checked in without a timestamp.
        (
            "tickets_checked_in_check",
            "'partner', 'a@x.com', true, NULL::timestamptz, 'confirmed'",
        ),
        // Checked in while still pending.
        (
            "tickets_checked_in_check",
            "'partner', 'a@x.com', true, now(), 'pending'",
        ),
        // Unknown status.
        (
            "tickets_status_check",
            "'partner', 'a@x.com', false, NULL::timestamptz, 'paid'",
        ),
    ];
    for (constraint, values) in statements {
        let sql = format!(
            "INSERT INTO tickets (id, code, event_id, channel, buyer_email, checked_in, \
             checked_in_at, status, price_paid_cents) \
             SELECT 'tkt_abcdefghij', 'ABCDEFGH', '{}', {values}, 10000",
            event.id().as_str()
        );
        let err = sqlx::query(&sql).execute(&pool).await.unwrap_err();
        assert_eq!(constraint_of(&err), constraint, "{values}");
    }
}

async fn insert_raw(pool: &PgPool, event_id: &EventId, code: &str) -> Result<(), sqlx::Error> {
    let id: String = format!("tkt_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    sqlx::query(
        "INSERT INTO tickets (id, code, event_id, status, channel, buyer_email, price_paid_cents) \
         VALUES ($1, $2, $3, 'pending', 'partner', 'contrato@example.com', 10000)",
    )
    .bind(id)
    .bind(code)
    .bind(event_id.as_str())
    .execute(pool)
    .await
    .map(|_| ())
}

fn constraint_of(err: &sqlx::Error) -> String {
    err.as_database_error()
        .and_then(|db| db.constraint())
        .unwrap_or_default()
        .to_owned()
}

fn scheduled(decision: PaymentDecision, due_at: DateTime<Utc>) -> ScheduledPayment {
    ScheduledPayment { decision, due_at }
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_payment_attempt_repository_round_trips_and_claims_due_attempts(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let attempts = PgPaymentAttemptRepository::new(pool.clone());
    let uow = PgUnitOfWork::new(pool.clone());
    let base = now();
    let mut stored = Vec::new();
    for (seconds, decision) in [
        (-10, PaymentDecision::Approve),
        (-20, PaymentDecision::Decline),
        (60, PaymentDecision::Approve),
    ] {
        let ticket = ticket_for(&event, partner().unwrap()).unwrap();
        store(&pool, &ticket).await.unwrap();
        let attempt = PaymentAttempt::create(
            ticket.id().clone(),
            CardLast4::create("0001").unwrap(),
            scheduled(decision, base + TimeDelta::seconds(seconds)),
            base,
        );
        let mut tx = uow.begin().await.unwrap();
        attempts.save(tx.as_mut(), &attempt).await.unwrap();
        tx.commit().await.unwrap();
        stored.push(attempt);
    }
    assert_eq!(
        attempts.find_by_id(stored[0].ticket_id()).await.unwrap(),
        Some(stored[0].clone())
    );

    // The one due first is claimed first; applying it takes it out of the queue.
    let mut tx = uow.begin().await.unwrap();
    let mut claimed = attempts
        .claim_next_due(tx.as_mut(), base)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.ticket_id(), stored[1].ticket_id());
    claimed.mark_applied(PaymentOutcome::Declined, base);
    attempts.save(tx.as_mut(), &claimed).await.unwrap();
    tx.commit().await.unwrap();
    let reread = attempts
        .find_by_id(claimed.ticket_id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reread.outcome(), Some(PaymentOutcome::Declined));
    assert_eq!(reread.applied_at(), Some(base));

    let mut tx = uow.begin().await.unwrap();
    let next = attempts.claim_next_due(tx.as_mut(), base).await.unwrap();
    assert_eq!(next.unwrap().ticket_id(), stored[0].ticket_id());
    drop(tx);

    // Nothing else is due.
    let mut tx = uow.begin().await.unwrap();
    let mut only = attempts
        .claim_next_due(tx.as_mut(), base)
        .await
        .unwrap()
        .unwrap();
    only.mark_applied(PaymentOutcome::Confirmed, base);
    attempts.save(tx.as_mut(), &only).await.unwrap();
    assert!(
        attempts
            .claim_next_due(tx.as_mut(), base)
            .await
            .unwrap()
            .is_none()
    );
    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_claim_next_due_skips_attempts_another_transaction_holds(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let attempts = PgPaymentAttemptRepository::new(pool.clone());
    let uow = PgUnitOfWork::new(pool.clone());
    let base = now();
    for seconds in [-20, -10] {
        let ticket = ticket_for(&event, partner().unwrap()).unwrap();
        store(&pool, &ticket).await.unwrap();
        let attempt = PaymentAttempt::create(
            ticket.id().clone(),
            CardLast4::create("0001").unwrap(),
            scheduled(PaymentDecision::Approve, base + TimeDelta::seconds(seconds)),
            base,
        );
        let mut tx = uow.begin().await.unwrap();
        attempts.save(tx.as_mut(), &attempt).await.unwrap();
        tx.commit().await.unwrap();
    }

    let mut first = uow.begin().await.unwrap();
    let mut second = uow.begin().await.unwrap();
    let one = attempts.claim_next_due(first.as_mut(), base).await.unwrap();
    let other = attempts
        .claim_next_due(second.as_mut(), base)
        .await
        .unwrap();

    let (one, other) = (one.unwrap(), other.unwrap());
    assert_ne!(one.ticket_id(), other.ticket_id());
    let mut third = uow.begin().await.unwrap();
    assert!(
        attempts
            .claim_next_due(third.as_mut(), base)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn payment_attempt_constraints_keep_only_four_digits(pool: PgPool) {
    let owner = participant(&pool, "organizador@x.com").await.unwrap();
    let event = published_event(&pool, owner).await.unwrap();
    let ticket = ticket_for(&event, partner().unwrap()).unwrap();
    store(&pool, &ticket).await.unwrap();

    for (card, constraint) in [
        ("4000000000000001", "payment_attempts_card_last4_check"),
        ("123", "payment_attempts_card_last4_check"),
        ("12ab", "payment_attempts_card_last4_check"),
    ] {
        let err = sqlx::query(
            "INSERT INTO payment_attempts (ticket_id, card_last4, decision, due_at) \
             VALUES ($1, $2, 'approve', now())",
        )
        .bind(ticket.id().as_str())
        .bind(card)
        .execute(&pool)
        .await
        .unwrap_err();
        assert_eq!(constraint_of(&err), constraint, "{card}");
    }
    let err = sqlx::query(
        "INSERT INTO payment_attempts (ticket_id, card_last4, decision, due_at, applied_at) \
         VALUES ($1, '0001', 'approve', now(), now())",
    )
    .bind(ticket.id().as_str())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(constraint_of(&err), "payment_attempts_applied_check");
}
