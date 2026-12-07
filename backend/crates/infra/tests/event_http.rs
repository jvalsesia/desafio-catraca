//! `/api/organizer/events*`, driven in memory with
//! `tower::ServiceExt::oneshot` over the in-memory fakes.

mod support;

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use chrono::Utc;
use domain::account::{Email, PasswordHash, Role, User, UserId, UserName, UserRepository};
use domain::event::Price;
use domain::shared::unit_of_work::UnitOfWork;
use domain::system::DatabaseStatus;
use domain::ticket::{
    Buyer, Purchase, Ticket, TicketCode, TicketId, TicketRepository, TicketStatus,
};
use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;
use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;
use serde_json::{Value, json};
use tower::ServiceExt;

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

const EVENTS: &str = "/api/organizer/events";

struct App {
    router: Router,
    users: Arc<InMemoryUserRepository>,
    events: Arc<InMemoryEventRepository>,
    tickets: Arc<InMemoryTicketRepository>,
}

fn app() -> App {
    let (router, users, _, events, tickets) = support::assemble(DatabaseStatus::Up);
    App {
        router,
        users,
        events,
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

/// Stores an account and logs it in: the `name=value` cookie of its session.
async fn session_of(app: &App, role: Role, email: &str) -> TestResult<String> {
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
    session.ok_or_else(|| body.into())
}

async fn organizer(app: &App) -> TestResult<String> {
    session_of(app, Role::Organizer, "a@catraca.dev").await
}

fn base_body() -> Value {
    json!({
        "name": "Show da Banda X",
        "startsAt": "2099-12-05T21:00:00-03:00",
        "venue": "Bar do Centro",
        "capacity": 2,
        "price": "100,00",
    })
}

async fn call(
    app: &App,
    method: Method,
    uri: &str,
    cookie: &str,
    body: Option<&Value>,
) -> TestResult<(StatusCode, Value)> {
    let body = body.map(Value::to_string);
    let (status, body, _) = send(app, method, uri, Some(cookie), body.as_deref()).await?;
    Ok((status, serde_json::from_str(&body)?))
}

/// Creates an event and returns its path.
async fn draft(app: &App, cookie: &str) -> TestResult<String> {
    let (_, body) = call(app, Method::POST, EVENTS, cookie, Some(&base_body())).await?;
    let id = body["event"]["id"].as_str().ok_or("no event id")?;
    Ok(format!("{EVENTS}/{id}"))
}

fn six_routes() -> [(Method, String); 6] {
    let one = format!("{EVENTS}/evt_zzzzzzzzzz");
    [
        (Method::GET, EVENTS.to_owned()),
        (Method::POST, EVENTS.to_owned()),
        (Method::GET, one.clone()),
        (Method::PUT, one.clone()),
        (Method::POST, format!("{one}/publish")),
        (Method::POST, format!("{one}/cancel")),
    ]
}

#[tokio::test]
async fn organizer_routes_require_organizer() {
    let app = app();
    let participant = session_of(&app, Role::Participant, "p@catraca.dev")
        .await
        .unwrap();
    let body = base_body().to_string();

    for (method, uri) in six_routes() {
        let (status, reply, _) = send(&app, method.clone(), &uri, None, Some(&body))
            .await
            .unwrap();
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(reply, r#"{"error":"unauthorized"}"#);

        let (status, reply, _) = send(&app, method.clone(), &uri, Some(&participant), Some(&body))
            .await
            .unwrap();
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply, r#"{"error":"forbidden"}"#);
    }
    assert_eq!(app.events.count(), 0);
}

#[tokio::test]
async fn create_route_returns_201_with_event() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();

    let (status, body) = call(&app, Method::POST, EVENTS, &cookie, Some(&base_body()))
        .await
        .unwrap();

    assert_eq!(status, StatusCode::CREATED);
    let event = body["event"].as_object().unwrap();
    assert_eq!(event.len(), 11, "{body}");
    assert!(event["id"].as_str().unwrap().starts_with("evt_"));
    assert_eq!(event["status"], "draft");
    assert_eq!(event["priceCents"], 10_000);
    assert_eq!(event["capacity"], 2);
    assert_eq!(event["startsAt"], "2099-12-05T21:00:00-03:00");
    assert!(event["createdAt"].as_str().unwrap().ends_with("-03:00"));
    assert_eq!(event["cancelledAt"], Value::Null);
    assert_eq!(event["occupiedSeats"], 0);
    assert_eq!(event["availableSeats"], 2);
}

#[tokio::test]
async fn create_route_reports_fields_and_wrong_types() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();

    let invalid = json!({"name": "AB", "venue": "X", "capacity": 10, "price": "50"});
    let (status, body) = call(&app, Method::POST, EVENTS, &cookie, Some(&invalid))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body,
        json!({"error": "validation_failed", "fields": {
            "name": "event_name_too_short",
            "venue": "venue_too_short",
            "startsAt": "invalid_starts_at",
        }})
    );

    let mut wrong_type = base_body();
    wrong_type["capacity"] = json!("2");
    for body in [wrong_type.to_string(), "[]".to_owned(), "{".to_owned()] {
        let (status, reply, _) = send(&app, Method::POST, EVENTS, Some(&cookie), Some(&body))
            .await
            .unwrap();
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(reply, r#"{"error":"invalid_request"}"#, "{body}");
    }
    assert_eq!(app.events.count(), 0);
}

#[tokio::test]
async fn lifecycle_routes_answer_with_the_event() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();
    let event = draft(&app, &cookie).await.unwrap();
    let publish = format!("{event}/publish");
    let cancel = format!("{event}/cancel");

    let (status, body) = call(&app, Method::POST, &cancel, &cookie, None)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, json!({"error": "event_not_published"}));

    let (status, body) = call(&app, Method::POST, &publish, &cookie, None)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["status"], "published");

    let (status, body) = call(&app, Method::POST, &publish, &cookie, None)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, json!({"error": "event_already_published"}));

    let mut edited = base_body();
    edited["capacity"] = json!(10);
    edited["price"] = json!("150,00");
    let (status, body) = call(&app, Method::PUT, &event, &cookie, Some(&edited))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["capacity"], 10);
    assert_eq!(body["event"]["priceCents"], 15_000);
    assert_eq!(body["event"]["status"], "published");

    let (status, body) = call(&app, Method::POST, &cancel, &cookie, None)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["status"], "cancelled");
    assert!(body["event"]["cancelledAt"].is_string());

    for (method, uri, sent) in [
        (Method::PUT, &event, Some(base_body())),
        (Method::PUT, &event, Some(json!({}))),
        (Method::POST, &publish, None),
        (Method::POST, &cancel, None),
    ] {
        let (status, body) = call(&app, method, uri, &cookie, sent.as_ref())
            .await
            .unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{uri}");
        assert_eq!(body, json!({"error": "event_cancelled"}), "{uri}");
    }
}

#[tokio::test]
async fn another_organizer_gets_event_not_found() {
    let app = app();
    let owner = organizer(&app).await.unwrap();
    let other = session_of(&app, Role::Organizer, "b@catraca.dev")
        .await
        .unwrap();
    let event = draft(&app, &owner).await.unwrap();

    for (method, uri) in [
        (Method::GET, event.clone()),
        (Method::PUT, event.clone()),
        (Method::POST, format!("{event}/publish")),
        (Method::POST, format!("{event}/cancel")),
        (Method::GET, format!("{EVENTS}/invalid")),
    ] {
        let (status, body) = call(&app, method.clone(), &uri, &other, Some(&base_body()))
            .await
            .unwrap();
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert_eq!(body, json!({"error": "event_not_found"}));
    }
    let (_, list) = call(&app, Method::GET, EVENTS, &other, None).await.unwrap();
    assert_eq!(list["total"], 0);
    let (_, body) = call(&app, Method::GET, &event, &owner, None).await.unwrap();
    assert_eq!(body["event"]["status"], "draft");
}

#[tokio::test]
async fn list_route_pages_the_callers_events() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();
    draft(&app, &cookie).await.unwrap();

    let uri = format!("{EVENTS}?page=1&pageSize=100");
    let (status, body) = call(&app, Method::GET, &uri, &cookie, None).await.unwrap();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["page"], 1);
    assert_eq!(body["pageSize"], 100);
    assert_eq!(body["total"], 1);
    let item = body["items"][0].as_object().unwrap();
    let mut members: Vec<&str> = item.keys().map(String::as_str).collect();
    members.sort_unstable();
    assert_eq!(members, ["id", "name", "startsAt", "status", "venue"]);

    let uri = format!("{EVENTS}?page=um");
    let (status, body) = call(&app, Method::GET, &uri, &cookie, None).await.unwrap();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body, json!({"error": "invalid_request"}));
}

/// Stores a ticket of `event` (the last path segment of `uri`) in `status`.
async fn add_ticket(app: &App, uri: &str, status: TicketStatus) -> TestResult<()> {
    let id = uri.rsplit('/').next().ok_or("no event id")?;
    let purchase = Purchase::create(
        domain::event::EventId::parse(id)?,
        Buyer::Participant(UserId::generate()),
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
    Ok(())
}

#[tokio::test]
async fn event_routes_show_seats() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();
    let event = draft(&app, &cookie).await.unwrap();
    let (_, published) = call(
        &app,
        Method::POST,
        &format!("{event}/publish"),
        &cookie,
        None,
    )
    .await
    .unwrap();
    assert_eq!(published["event"]["occupiedSeats"], 0);
    assert_eq!(published["event"]["availableSeats"], 2);
    add_ticket(&app, &event, TicketStatus::Pending)
        .await
        .unwrap();
    add_ticket(&app, &event, TicketStatus::Declined)
        .await
        .unwrap();

    let (status, body) = call(&app, Method::GET, &event, &cookie, None)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["occupiedSeats"], 1);
    assert_eq!(body["event"]["availableSeats"], 1);

    add_ticket(&app, &event, TicketStatus::Confirmed)
        .await
        .unwrap();
    let (_, body) = call(&app, Method::GET, &event, &cookie, None)
        .await
        .unwrap();
    assert_eq!(body["event"]["occupiedSeats"], 2);
    assert_eq!(body["event"]["availableSeats"], 0);

    let (status, body) = call(&app, Method::PUT, &event, &cookie, Some(&base_body()))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["occupiedSeats"], 2);
    assert_eq!(body["event"]["availableSeats"], 0);

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{event}/cancel"),
        &cookie,
        None,
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["status"], "cancelled");
    assert_eq!(body["event"]["occupiedSeats"], 0);
    assert_eq!(body["event"]["availableSeats"], 0);
    let (_, body) = call(&app, Method::GET, &event, &cookie, None)
        .await
        .unwrap();
    assert_eq!(body["event"]["occupiedSeats"], 0);
    assert_eq!(body["event"]["availableSeats"], 0);
}

#[tokio::test]
async fn edit_route_reports_capacity_below_occupied() {
    let app = app();
    let cookie = organizer(&app).await.unwrap();
    let event = draft(&app, &cookie).await.unwrap();
    let mut grown = base_body();
    grown["capacity"] = json!(5);
    call(&app, Method::PUT, &event, &cookie, Some(&grown))
        .await
        .unwrap();
    for status in [
        TicketStatus::Pending,
        TicketStatus::Confirmed,
        TicketStatus::Confirmed,
        TicketStatus::Declined,
    ] {
        add_ticket(&app, &event, status).await.unwrap();
    }
    let mut smaller = base_body();
    smaller["capacity"] = json!(2);

    let (status, raw, _) = send(
        &app,
        Method::PUT,
        &event,
        Some(&cookie),
        Some(&smaller.to_string()),
    )
    .await
    .unwrap();

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        raw,
        r#"{"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":3}"#
    );
    let (_, body) = call(&app, Method::GET, &event, &cookie, None)
        .await
        .unwrap();
    assert_eq!(body["event"]["capacity"], 5);

    // Other capacity errors keep the plain envelope.
    smaller["capacity"] = json!(0);
    let (status, raw, _) = send(
        &app,
        Method::PUT,
        &event,
        Some(&cookie),
        Some(&smaller.to_string()),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        raw,
        r#"{"error":"validation_failed","fields":{"capacity":"invalid_capacity"}}"#
    );

    smaller["capacity"] = json!(3);
    let (status, body) = call(&app, Method::PUT, &event, &cookie, Some(&smaller))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["event"]["capacity"], 3);
    assert_eq!(body["event"]["availableSeats"], 0);
}
