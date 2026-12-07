//! `/api/auth/*` and the authentication layer, driven in memory with
//! `tower::ServiceExt::oneshot` over the in-memory fakes.

mod support;

use std::time::Duration;

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use domain::account::{Email, PasswordHash, Role, User, UserId, UserName, UserRepository};
use domain::system::DatabaseStatus;
use infra::gateway::fixed_clock_gateway::FixedClockGateway;
use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;
use support::SESSION_TTL;
use tower::ServiceExt;

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

struct App {
    router: Router,
    users: Arc<InMemoryUserRepository>,
    clock: Arc<FixedClockGateway>,
}

struct Reply {
    status: StatusCode,
    cookies: Vec<String>,
    body: String,
}

impl Reply {
    /// The `name=value` pair a browser would send back.
    fn session(&self) -> Option<String> {
        self.cookies
            .iter()
            .filter_map(|cookie| cookie.split(';').next())
            .find(|pair| pair.starts_with("catraca_session="))
            .map(str::to_owned)
    }
}

async fn send(
    app: &App,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    body: Option<&str>,
) -> TestResult<Reply> {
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
    let mut cookies = Vec::new();
    for value in response.headers().get_all(header::SET_COOKIE) {
        cookies.push(value.to_str()?.to_owned());
    }
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    Ok(Reply {
        status,
        cookies,
        body: String::from_utf8(bytes.to_vec())?,
    })
}

async fn get(app: &App, uri: &str, cookie: Option<&str>) -> TestResult<Reply> {
    send(app, Method::GET, uri, cookie, None).await
}

async fn post(app: &App, uri: &str, cookie: Option<&str>, body: &str) -> TestResult<Reply> {
    send(app, Method::POST, uri, cookie, Some(body)).await
}

async fn logout(app: &App, cookie: Option<&str>) -> TestResult<Reply> {
    send(app, Method::POST, "/api/auth/logout", cookie, None).await
}

const ANA: &str = r#"{"name":"Ana Souza","email":"Ana@Example.com","password":"segredo123"}"#;

fn app() -> App {
    let (router, users, clock, _, _) = support::assemble(DatabaseStatus::Up);
    App {
        router,
        users,
        clock,
    }
}

/// An app holding the seeded organizer's equivalent.
async fn app_with_organizer() -> TestResult<App> {
    let app = app();
    let organizer = User::restore(
        UserId::generate(),
        UserName::from_trusted("Organizador A".to_owned()),
        Email::from_trusted("organizador.a@catraca.dev".to_owned()),
        Role::Organizer,
        PasswordHash::from_trusted("fake$catraca123".to_owned()),
        Default::default(),
    );
    app.users.save(&organizer).await?;
    Ok(app)
}

async fn organizer_session(app: &App) -> TestResult<String> {
    let reply = post(
        app,
        "/api/auth/login",
        None,
        r#"{"email":" Organizador.A@Catraca.dev ","password":"catraca123"}"#,
    )
    .await?;
    reply.session().ok_or_else(|| reply.body.into())
}

#[tokio::test]
async fn signup_route_sets_session_cookie_attributes() {
    let app = app();

    let reply = post(&app, "/api/auth/signup", None, ANA).await.unwrap();

    assert_eq!(reply.status, StatusCode::CREATED);
    assert_eq!(
        reply.cookies,
        ["catraca_session=token-1; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800"]
    );
    let body: serde_json::Value = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(body["user"]["name"], "Ana Souza");
    assert_eq!(body["user"]["email"], "ana@example.com");
    assert_eq!(body["user"]["role"], "participant");
    assert!(!body["user"]["id"].as_str().unwrap().is_empty());
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
    assert_eq!(body["user"].as_object().unwrap().len(), 4, "{body}");

    let session = reply.session().unwrap();
    let me = get(&app, "/api/auth/me", Some(&session)).await.unwrap();
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body, reply.body);
}

#[tokio::test]
async fn signup_route_ignores_role_field() {
    let body =
        r#"{"name":"Quer Organizar","email":"q@x.com","password":"segredo123","role":"organizer"}"#;

    let reply = post(&app(), "/api/auth/signup", None, body).await.unwrap();

    assert_eq!(reply.status, StatusCode::CREATED);
    assert!(
        reply.body.contains(r#""role":"participant""#),
        "{}",
        reply.body
    );
}

#[tokio::test]
async fn signup_route_reports_field_errors() {
    let body = r#"{"name":"Ana Souza","email":"ana","password":"1234567"}"#;

    let reply = post(&app(), "/api/auth/signup", None, body).await.unwrap();

    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.body,
        r#"{"error":"validation_failed","fields":{"email":"invalid_email","password":"password_too_short"}}"#
    );
    assert!(reply.cookies.is_empty());
}

#[tokio::test]
async fn signup_route_rejects_a_taken_email() {
    let app = app();
    post(&app, "/api/auth/signup", None, ANA).await.unwrap();
    let again = r#"{"name":"Outra Pessoa","email":"ANA@example.COM","password":"segredo123"}"#;

    let reply = post(&app, "/api/auth/signup", None, again).await.unwrap();

    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.body, r#"{"error":"email_taken"}"#);
    assert!(reply.cookies.is_empty());
    assert_eq!(app.users.count(), 1);
}

#[tokio::test]
async fn signup_route_needs_every_member() {
    let reply = post(&app(), "/api/auth/signup", None, r#"{"name":"Ana"}"#)
        .await
        .unwrap();

    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body, r#"{"error":"invalid_request"}"#);
}

#[tokio::test]
async fn there_is_no_organizer_creation_route() {
    let app = app();
    for uri in [
        "/api/organizers",
        "/api/auth/organizers",
        "/api/auth/signup/organizer",
        "/api/users",
        "/api/admin/users",
    ] {
        let reply = post(&app, uri, None, ANA).await.unwrap();

        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(reply.body, r#"{"error":"not_found"}"#, "{uri}");
    }
    assert_eq!(app.users.count(), 0);
}

#[tokio::test]
async fn login_route_opens_a_session() {
    let app = app_with_organizer().await.unwrap();

    let reply = post(
        &app,
        "/api/auth/login",
        None,
        r#"{"email":"organizador.a@catraca.dev","password":"catraca123"}"#,
    )
    .await
    .unwrap();

    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply.body.contains(r#""role":"organizer""#),
        "{}",
        reply.body
    );
    assert!(reply.cookies[0].contains("HttpOnly"), "{:?}", reply.cookies);
}

#[tokio::test]
async fn login_route_gives_one_answer_for_every_mismatch() {
    let app = app_with_organizer().await.unwrap();
    for body in [
        r#"{"email":"organizador.a@catraca.dev","password":"senha-errada"}"#,
        r#"{"email":"ninguem@catraca.dev","password":"catraca123"}"#,
        r#"{"email":"sem-arroba","password":"x"}"#,
    ] {
        let reply = post(&app, "/api/auth/login", None, body).await.unwrap();

        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{body}");
        assert_eq!(reply.body, r#"{"error":"invalid_credentials"}"#, "{body}");
        assert!(reply.cookies.is_empty(), "{body}");
    }
}

#[tokio::test]
async fn me_route_requires_session() {
    let app = app();

    let anonymous = get(&app, "/api/auth/me", None).await.unwrap();
    let garbage = get(&app, "/api/auth/me", Some("catraca_session=valor-invalido"))
        .await
        .unwrap();

    for reply in [&anonymous, &garbage] {
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.body, r#"{"error":"unauthorized"}"#);
    }
    assert!(anonymous.cookies.is_empty());
    assert!(garbage.cookies[0].ends_with("Max-Age=0"), "stale cookie");
}

#[tokio::test]
async fn a_stale_cookie_does_not_break_public_routes() {
    let reply = get(&app(), "/health", Some("catraca_session=valor-invalido"))
        .await
        .unwrap();

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body, r#"{"status":"ok"}"#);
    assert!(reply.cookies.is_empty());
}

#[tokio::test]
async fn logout_route_clears_cookie() {
    let app = app_with_organizer().await.unwrap();
    let session = organizer_session(&app).await.unwrap();
    // Old enough to be touched on the way in: logout must still have the last
    // word on the cookie.
    app.clock.advance(Duration::from_secs(90));

    let reply = logout(&app, Some(&session)).await.unwrap();

    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(
        reply.cookies,
        ["catraca_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"]
    );
    let me = get(&app, "/api/auth/me", Some(&session)).await.unwrap();
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(me.body, r#"{"error":"unauthorized"}"#);
}

#[tokio::test]
async fn logout_route_without_a_session_is_204() {
    let reply = logout(&app(), None).await.unwrap();

    assert_eq!(reply.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_idle_session_expires_and_a_used_one_slides() {
    let app = app_with_organizer().await.unwrap();
    let session = organizer_session(&app).await.unwrap();
    let almost = SESSION_TTL - Duration::from_secs(1);

    app.clock.advance(almost);
    let used = get(&app, "/api/auth/me", Some(&session)).await.unwrap();
    assert_eq!(used.status, StatusCode::OK);
    assert!(used.cookies[0].starts_with(&session), "{:?}", used.cookies);
    assert!(used.cookies[0].ends_with("Max-Age=604800"));

    app.clock.advance(almost);
    let slid = get(&app, "/api/auth/me", Some(&session)).await.unwrap();
    assert_eq!(slid.status, StatusCode::OK);

    app.clock.advance(SESSION_TTL);
    let expired = get(&app, "/api/auth/me", Some(&session)).await.unwrap();
    assert_eq!(expired.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn access_route_follows_the_role() {
    let app = app_with_organizer().await.unwrap();
    let organizer = organizer_session(&app).await.unwrap();
    let participant = post(&app, "/api/auth/signup", None, ANA)
        .await
        .unwrap()
        .session()
        .unwrap();
    let (allowed, anonymous, forbidden) = (
        (StatusCode::NO_CONTENT, ""),
        (StatusCode::UNAUTHORIZED, r#"{"error":"unauthorized"}"#),
        (StatusCode::FORBIDDEN, r#"{"error":"forbidden"}"#),
    );
    let cases = [
        ("organizer", None, anonymous),
        ("participant", None, anonymous),
        ("organizer", Some(&participant), forbidden),
        ("participant", Some(&participant), allowed),
        ("organizer", Some(&organizer), allowed),
        ("participant", Some(&organizer), forbidden),
    ];

    for (area, cookie, expected) in cases {
        let uri = format!("/api/auth/access/{area}");
        let reply = get(&app, &uri, cookie.map(String::as_str)).await.unwrap();

        assert_eq!(
            (reply.status, reply.body.as_str()),
            expected,
            "{area} {cookie:?}"
        );
    }
}

#[tokio::test]
async fn access_route_unknown_area_is_404() {
    let reply = get(&app(), "/api/auth/access/admin", None).await.unwrap();

    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.body, r#"{"error":"not_found"}"#);
}
