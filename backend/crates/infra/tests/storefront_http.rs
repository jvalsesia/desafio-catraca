//! `/api/storefront/*`, driven in memory with `tower::ServiceExt::oneshot`
//! over the in-memory fakes.

mod support;

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use chrono::Utc;
use domain::account::{Email, PasswordHash, Role, User, UserId, UserName, UserRepository};
use domain::event::{EventId, Price};
use domain::shared::unit_of_work::UnitOfWork;
use domain::system::DatabaseStatus;
use domain::ticket::{
    Buyer, Purchase, SalesChannel, Ticket, TicketCode, TicketId, TicketRepository, TicketStatus,
};
use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;
use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;
use serde_json::{Value, json};
use tower::ServiceExt;

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

const EVENTS: &str = "/api/storefront/events";
const TICKETS: &str = "/api/storefront/tickets";
const ORGANIZER_EVENTS: &str = "/api/organizer/events";

struct App {
    router: Router,
    users: Arc<InMemoryUserRepository>,
    tickets: Arc<InMemoryTicketRepository>,
}

fn app() -> App {
    let (router, users, _, _, tickets) = support::assemble(DatabaseStatus::Up);
    App {
        router,
        users,
        tickets,
    }
}

async fn send(
    app: &App,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    body: Option<&str>,
) -> TestResult<(StatusCode, String, Option<String>)> {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    if body.is_some() {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    let request = request.body(body.map_or_else(Body::empty, |b| Body::from(b.to_owned())))?;
    let response = app.router.clone().oneshot(request).await?;
    let status = response.status();
    let session = response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| cookie.split(';').next())
        .map(str::to_owned);
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    Ok((status, String::from_utf8(bytes.to_vec())?, session))
}

async fn call(
    app: &App,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    body: Option<&str>,
) -> TestResult<(StatusCode, Value)> {
    let (status, body, _) = send(app, method, uri, cookie, body).await?;
    Ok((status, serde_json::from_str(&body)?))
}

/// Stores an account and logs it in: the cookie and the user id.
async fn account(app: &App, role: Role, email: &str) -> TestResult<(String, UserId)> {
    let user = User::restore(
        UserId::generate(),
        UserName::from_trusted("Pessoa".to_owned()),
        Email::from_trusted(email.to_owned()),
        role,
        PasswordHash::from_trusted("fake$catraca123".to_owned()),
        Default::default(),
    );
    app.users.save(&user).await?;
    let credentials = json!({"email": email, "password": "catraca123"}).to_string();
    let (_, body, session) = send(
        app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(&credentials),
    )
    .await?;
    Ok((session.ok_or(body)?, user.id()))
}

async fn organizer(app: &App) -> TestResult<String> {
    Ok(account(app, Role::Organizer, "a@catraca.dev").await?.0)
}

async fn participant(app: &App, email: &str) -> TestResult<(String, UserId)> {
    account(app, Role::Participant, email).await
}

/// A draft event of the organizer; returns its id.
async fn draft(
    app: &App,
    cookie: &str,
    name: &str,
    starts_at: &str,
    capacity: u32,
) -> TestResult<String> {
    let body = json!({
        "name": name,
        "startsAt": starts_at,
        "venue": "Bar do Centro",
        "capacity": capacity,
        "price": "100,00",
    })
    .to_string();
    let (status, body) = call(
        app,
        Method::POST,
        ORGANIZER_EVENTS,
        Some(cookie),
        Some(&body),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    Ok(body["event"]["id"]
        .as_str()
        .ok_or("no event id")?
        .to_owned())
}

async fn transition(app: &App, cookie: &str, id: &str, action: &str) -> TestResult<()> {
    let uri = format!("{ORGANIZER_EVENTS}/{id}/{action}");
    let (status, body) = call(app, Method::POST, &uri, Some(cookie), None).await?;
    assert_eq!(status, StatusCode::OK, "{body}");
    Ok(())
}

async fn published(
    app: &App,
    cookie: &str,
    name: &str,
    starts_at: &str,
    capacity: u32,
) -> TestResult<String> {
    let id = draft(app, cookie, name, starts_at, capacity).await?;
    transition(app, cookie, &id, "publish").await?;
    Ok(id)
}

const LATE: &str = "2099-12-05T21:00:00-03:00";
const EARLY: &str = "2099-12-01T20:00:00-03:00";

fn purchase_body(card: &str) -> String {
    json!({ "cardNumber": card }).to_string()
}

fn names(body: &Value) -> Vec<&str> {
    body["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["name"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// Stores a storefront ticket of `event_id` in `status`, bought by `buyer`.
async fn store_ticket(
    app: &App,
    event_id: &str,
    buyer: Buyer,
    status: TicketStatus,
) -> TestResult<Ticket> {
    let purchase = Purchase::create(
        EventId::parse(event_id)?,
        buyer,
        Price::from_trusted(10_000),
        Utc::now(),
    );
    let ticket = Ticket::restore(
        TicketId::generate(),
        TicketCode::generate(),
        status,
        purchase,
        None,
    );
    let mut tx = InMemoryUnitOfWork::new().begin().await?;
    app.tickets.save(tx.as_mut(), &ticket).await?;
    tx.commit().await?;
    Ok(ticket)
}

#[tokio::test]
async fn storefront_events_are_public() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let (buyer, _) = participant(&app, "ana@example.com").await?;
    published(&app, &a, "Depois", LATE, 2).await?;
    published(&app, &a, "Antes", EARLY, 3).await?;
    draft(&app, &a, "Rascunho", LATE, 2).await?;
    let cancelled = published(&app, &a, "Cancelado", LATE, 2).await?;
    transition(&app, &a, &cancelled, "cancel").await?;

    let (status, visitor) = call(&app, Method::GET, EVENTS, None, None).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&visitor), ["Antes", "Depois"]);
    let item = &visitor["items"][1];
    assert_eq!(item["startsAt"], LATE);
    assert_eq!(item["priceCents"], 10_000);
    assert_eq!(item["availableSeats"], 2);
    let mut members: Vec<&str> = item
        .as_object()
        .ok_or("not an object")?
        .keys()
        .map(String::as_str)
        .collect();
    members.sort_unstable();
    assert_eq!(
        members,
        [
            "availableSeats",
            "id",
            "name",
            "priceCents",
            "startsAt",
            "venue"
        ]
    );

    for cookie in [buyer.as_str(), a.as_str(), "catraca_session=stale-token"] {
        let (status, body) = call(&app, Method::GET, EVENTS, Some(cookie), None).await?;
        assert_eq!(status, StatusCode::OK, "{cookie}");
        assert_eq!(body, visitor, "{cookie}");
    }
    Ok(())
}

#[tokio::test]
async fn storefront_events_are_empty_without_published_events() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    draft(&app, &a, "Rascunho", LATE, 2).await?;

    let (status, body) = call(&app, Method::GET, EVENTS, None, None).await?;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"items": []}));
    Ok(())
}

#[tokio::test]
async fn storefront_event_shows_its_seats() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let (_, buyer_id) = participant(&app, "ana@example.com").await?;
    let id = published(&app, &a, "Show", LATE, 2).await?;
    store_ticket(
        &app,
        &id,
        Buyer::Participant(buyer_id),
        TicketStatus::Pending,
    )
    .await?;
    store_ticket(
        &app,
        &id,
        Buyer::Participant(buyer_id),
        TicketStatus::Declined,
    )
    .await?;

    let (status, body) = call(&app, Method::GET, &format!("{EVENTS}/{id}"), None, None).await?;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["id"], id);
    assert_eq!(body["event"]["availableSeats"], 1);
    assert_eq!(body["event"].as_object().map(serde_json::Map::len), Some(6));
    Ok(())
}

#[tokio::test]
async fn storefront_event_unavailable_is_event_not_available() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let unpublished = draft(&app, &a, "Rascunho", LATE, 2).await?;
    let cancelled = published(&app, &a, "Cancelado", LATE, 2).await?;
    transition(&app, &a, &cancelled, "cancel").await?;

    for id in [
        unpublished.as_str(),
        cancelled.as_str(),
        "evt_zzzzzzzzzz",
        "not-an-id",
    ] {
        let (status, body) = call(&app, Method::GET, &format!("{EVENTS}/{id}"), None, None).await?;
        assert_eq!(status, StatusCode::NOT_FOUND, "{id}");
        assert_eq!(body, json!({"error": "event_not_available"}), "{id}");
    }
    Ok(())
}

#[tokio::test]
async fn storefront_purchase_requires_a_session() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let id = published(&app, &a, "Show", LATE, 2).await?;
    let uri = format!("{EVENTS}/{id}/tickets");

    for body in [Some(purchase_body("4000000000000001")), None] {
        let (status, answer) = call(&app, Method::POST, &uri, None, body.as_deref()).await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer, json!({"error": "unauthorized"}));
    }
    assert_eq!(app.tickets.count(), 0);
    Ok(())
}

#[tokio::test]
async fn storefront_purchase_requires_a_participant() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let id = published(&app, &a, "Show", LATE, 2).await?;

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{EVENTS}/{id}/tickets"),
        Some(&a),
        Some(&purchase_body("4000000000000001")),
    )
    .await?;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "forbidden"}));
    assert_eq!(app.tickets.count(), 0);
    Ok(())
}

#[tokio::test]
async fn storefront_purchase_returns_201_with_the_ticket() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let (buyer, buyer_id) = participant(&app, "ana@example.com").await?;
    let id = published(&app, &a, "Show", LATE, 2).await?;

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{EVENTS}/{id}/tickets"),
        Some(&buyer),
        Some(&purchase_body("4000000000000001")),
    )
    .await?;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["status"], "pending");
    assert!(
        body["ticketId"]
            .as_str()
            .is_some_and(|id| id.starts_with("tkt_"))
    );
    assert_eq!(body["code"].as_str().map(str::len), Some(8));
    let stored = app.tickets.all();
    assert_eq!(stored.len(), 1);
    let buyer_of = stored[0].purchase().buyer();
    assert_eq!(buyer_of.channel(), SalesChannel::Storefront);
    assert_eq!(buyer_of.user_id(), Some(buyer_id));
    Ok(())
}

#[tokio::test]
async fn storefront_purchase_maps_errors() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let (buyer, buyer_id) = participant(&app, "ana@example.com").await?;
    let open = published(&app, &a, "Aberto", LATE, 2).await?;
    let unpublished = draft(&app, &a, "Rascunho", LATE, 2).await?;
    let full = published(&app, &a, "Lotado", LATE, 1).await?;
    store_ticket(
        &app,
        &full,
        Buyer::Participant(buyer_id),
        TicketStatus::Pending,
    )
    .await?;
    let before = app.tickets.count();

    let cases = [
        (
            &open,
            purchase_body("123"),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
        ),
        (
            &open,
            purchase_body("4000 0000 0000 0001"),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
        ),
        (
            &open,
            "{}".to_owned(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
        ),
        (
            &unpublished,
            purchase_body("4000000000000001"),
            StatusCode::NOT_FOUND,
            "event_not_available",
        ),
        (
            &full,
            purchase_body("4000000000000001"),
            StatusCode::CONFLICT,
            "sold_out",
        ),
    ];
    for (id, body, expected, code) in cases {
        let (status, answer) = call(
            &app,
            Method::POST,
            &format!("{EVENTS}/{id}/tickets"),
            Some(&buyer),
            Some(&body),
        )
        .await?;
        assert_eq!(status, expected, "{body}");
        assert_eq!(answer, json!({"error": code}), "{body}");
    }
    assert_eq!(app.tickets.count(), before);
    Ok(())
}

#[tokio::test]
async fn storefront_tickets_require_a_participant() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;

    let (status, body) = call(&app, Method::GET, TICKETS, None, None).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));

    let (status, body) = call(&app, Method::GET, TICKETS, Some(&a), None).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "forbidden"}));
    Ok(())
}

#[tokio::test]
async fn storefront_tickets_list_has_the_agreed_shape() -> TestResult<()> {
    let app = app();
    let a = organizer(&app).await?;
    let (buyer, _) = participant(&app, "ana@example.com").await?;
    let (other, _) = participant(&app, "bia@example.com").await?;
    let id = published(&app, &a, "Show", LATE, 5).await?;
    let (_, bought) = call(
        &app,
        Method::POST,
        &format!("{EVENTS}/{id}/tickets"),
        Some(&buyer),
        Some(&purchase_body("4000000000000001")),
    )
    .await?;

    let (status, body) = call(&app, Method::GET, TICKETS, Some(&buyer), None).await?;

    assert_eq!(status, StatusCode::OK);
    let items = body["items"].as_array().ok_or("no items")?;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item["id"], bought["ticketId"]);
    assert_eq!(item["code"], bought["code"]);
    assert_eq!(item["status"], "pending");
    assert!(
        item["createdAt"]
            .as_str()
            .is_some_and(|at| at.ends_with("-03:00"))
    );
    assert_eq!(
        item["event"],
        json!({"id": id, "name": "Show", "startsAt": LATE, "venue": "Bar do Centro"})
    );
    assert_eq!(item.as_object().map(serde_json::Map::len), Some(5));

    let (_, empty) = call(&app, Method::GET, TICKETS, Some(&other), None).await?;
    assert_eq!(empty, json!({"items": []}));
    Ok(())
}
