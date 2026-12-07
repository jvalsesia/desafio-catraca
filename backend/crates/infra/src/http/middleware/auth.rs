//! Authentication: who is calling. What they may do is decided by the use
//! cases, from the [`Actor`] the extractors hand to the handlers.

use std::sync::Arc;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use domain::account::Actor;
use domain::shared::errors::AppError;
use usecase::account::authenticate_account::{
    AuthenticateAccountInput, AuthenticateAccountUseCase,
};

use super::session_cookie;
use crate::http::error::HttpError;

/// Only responses under this prefix tell the browser to drop a dead cookie.
const AUTH_ROUTES: &str = "/api/auth/";

/// Request extension: the session could not be checked (a dependency failed),
/// so the caller is neither known nor known to be anonymous.
#[derive(Debug, Clone, Copy)]
struct SessionCheckFailed;

/// Layer for every route: turns the session cookie into the request's actor.
///
/// A request without a cookie, or with an unknown or expired one, goes on as
/// anonymous: a stale cookie never breaks a public page. Only routes that take
/// [`CurrentUser`] answer `401`. When the session was touched, the cookie is
/// sent again with a fresh `Max-Age`.
pub async fn authenticate(
    State(authenticate_account): State<Arc<AuthenticateAccountUseCase>>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(session_token) = session_cookie::session_token(request.headers()) else {
        return next.run(request).await;
    };
    let input = AuthenticateAccountInput {
        session_token: session_token.clone(),
    };
    let mut cookie = None;
    match authenticate_account.execute(input).await {
        Ok(output) => match output.actor {
            Some(actor) => {
                request.extensions_mut().insert(actor);
                if output.session_touched {
                    cookie = session_cookie::issued(&session_token, output.session_ttl).ok();
                }
            }
            None if request.uri().path().starts_with(AUTH_ROUTES) => {
                cookie = Some(session_cookie::cleared());
            }
            None => {}
        },
        Err(err) => {
            tracing::error!(error = ?err, "cannot check the session");
            request.extensions_mut().insert(SessionCheckFailed);
        }
    }

    let mut response = next.run(request).await;
    // A handler that set the cookie itself (login, logout) has the last word.
    if let Some(cookie) = cookie
        && !session_cookie::is_decided_by(response.headers())
    {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

/// The authenticated caller. Taking it makes a route require a session:
/// anonymous requests get `401 {"error":"unauthorized"}`.
#[derive(Debug, Clone, Copy)]
pub struct CurrentUser(pub Actor);

/// The caller, when there is one. For routes open to visitors.
#[derive(Debug, Clone, Copy)]
pub struct MaybeUser(pub Option<Actor>);

impl<S: Send + Sync> FromRequestParts<S> for MaybeUser {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if parts.extensions.get::<SessionCheckFailed>().is_some() {
            return Err(AppError::unavailable("the session could not be checked").into());
        }
        Ok(Self(parts.extensions.get::<Actor>().copied()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let MaybeUser(actor) = MaybeUser::from_request_parts(parts, state).await?;
        actor
            .map(Self)
            .ok_or_else(|| AppError::unauthorized().into())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::StatusCode;
    use axum::middleware::from_fn_with_state;
    use axum::routing::get;
    use domain::account::{
        ClockGateway, Email, PasswordHash, Session, SessionRepository, SessionTokenGateway, User,
        UserName, UserRepository,
    };
    use tower::ServiceExt;

    use super::*;
    use crate::gateway::fixed_clock_gateway::FixedClockGateway;
    use crate::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
    use crate::repository::account::in_memory_session_repository::InMemorySessionRepository;
    use crate::repository::account::in_memory_user_repository::InMemoryUserRepository;

    const WEEK: Duration = Duration::from_secs(604_800);

    async fn private(CurrentUser(actor): CurrentUser) -> &'static str {
        actor.role().as_str()
    }

    async fn public(MaybeUser(actor): MaybeUser) -> &'static str {
        actor.map_or("visitor", |actor| actor.role().as_str())
    }

    /// A router behind the layer, with one participant session (`token-1`).
    async fn app() -> (Router, Arc<FixedClockGateway>) {
        let users = Arc::new(InMemoryUserRepository::new());
        let sessions = Arc::new(InMemorySessionRepository::new());
        let tokens = Arc::new(InMemorySessionTokenGateway::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
        let user = User::create(
            UserName::from_trusted("Ana Souza".to_owned()),
            Email::from_trusted("ana@x.com".to_owned()),
            PasswordHash::from_trusted("fake$segredo123".to_owned()),
            Default::default(),
        );
        users.save(&user).await.unwrap();
        let (_, hash) = tokens.issue().unwrap();
        let session = Session::create(hash, user.id(), clock.now());
        sessions.save(&session).await.unwrap();
        let use_case = Arc::new(AuthenticateAccountUseCase::new(
            users,
            sessions,
            tokens,
            clock.clone(),
            WEEK,
        ));
        let router = Router::new()
            .route("/private", get(private))
            .route("/public", get(public))
            .route("/api/auth/public", get(public))
            .layer(from_fn_with_state(use_case, authenticate));
        (router, clock)
    }

    /// `(status, Set-Cookie values, body)`.
    async fn call(
        router: &Router,
        uri: &str,
        cookie: Option<&str>,
    ) -> (StatusCode, Vec<String>, String) {
        let mut request = Request::get(uri);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let response = router
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let cookies = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_owned())
            .collect();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, cookies, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn a_live_session_identifies_the_caller() {
        let (router, _) = app().await;

        let (status, cookies, body) =
            call(&router, "/private", Some("catraca_session=token-1")).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "participant");
        assert!(cookies.is_empty(), "an untouched session keeps its cookie");
    }

    #[tokio::test]
    async fn current_user_rejects_anonymous_requests() {
        let (router, _) = app().await;

        for cookie in [None, Some("catraca_session=valor-invalido")] {
            let (status, _, body) = call(&router, "/private", cookie).await;

            assert_eq!(status, StatusCode::UNAUTHORIZED, "{cookie:?}");
            assert_eq!(body, r#"{"error":"unauthorized"}"#, "{cookie:?}");
        }
    }

    #[tokio::test]
    async fn a_stale_cookie_leaves_public_routes_working() {
        let (router, _) = app().await;
        let stale = Some("catraca_session=valor-invalido");

        let (status, cookies, body) = call(&router, "/public", stale).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "visitor"));
        assert!(cookies.is_empty());

        let (status, cookies, _) = call(&router, "/api/auth/public", stale).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            cookies,
            ["catraca_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"]
        );
    }

    #[tokio::test]
    async fn a_touched_session_sends_the_cookie_again() {
        let (router, clock) = app().await;
        clock.advance(Duration::from_secs(90));

        let (_, cookies, _) = call(&router, "/private", Some("catraca_session=token-1")).await;

        assert_eq!(
            cookies,
            ["catraca_session=token-1; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800"]
        );
    }
}
