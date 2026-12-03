//! The application as `app/src/main.rs` assembles it, over the in-memory
//! fakes. Shared by the HTTP integration tests.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::middleware::from_fn_with_state;
use domain::system::DatabaseStatus;
use infra::gateway::fixed_clock_gateway::FixedClockGateway;
use infra::gateway::in_memory_password_hasher_gateway::InMemoryPasswordHasherGateway;
use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
use infra::http::middleware::auth::authenticate;
use infra::http::router::{HttpDeps, build_router};
use infra::queries::system::in_memory_system_queries::InMemorySystemQueries;
use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;
use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;
use usecase::account::authenticate_account::AuthenticateAccountUseCase;
use usecase::account::check_access_account::CheckAccessAccountUseCase;
use usecase::account::get_current_account::GetCurrentAccountUseCase;
use usecase::account::log_in_account::LogInAccountUseCase;
use usecase::account::log_out_account::LogOutAccountUseCase;
use usecase::account::sign_up_account::SignUpAccountUseCase;
use usecase::system::check_health::CheckHealthUseCase;

pub const SESSION_TTL: Duration = Duration::from_secs(604_800);

/// The router, with the account store and the clock behind it.
pub type Parts = (Router, Arc<InMemoryUserRepository>, Arc<FixedClockGateway>);

pub fn assemble(status: DatabaseStatus) -> Parts {
    let users = Arc::new(InMemoryUserRepository::new());
    let sessions = Arc::new(InMemorySessionRepository::new());
    let hasher = Arc::new(InMemoryPasswordHasherGateway::new());
    let tokens = Arc::new(InMemorySessionTokenGateway::new());
    let clock = Arc::new(FixedClockGateway::starting_now());
    let deps = HttpDeps {
        check_health: Arc::new(CheckHealthUseCase::new(Arc::new(
            InMemorySystemQueries::new(status),
        ))),
        sign_up_account: Arc::new(SignUpAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            hasher.clone(),
            tokens.clone(),
            clock.clone(),
            SESSION_TTL,
        )),
        log_in_account: Arc::new(LogInAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            hasher,
            tokens.clone(),
            clock.clone(),
            SESSION_TTL,
        )),
        log_out_account: Arc::new(LogOutAccountUseCase::new(sessions.clone(), tokens.clone())),
        authenticate_account: Arc::new(AuthenticateAccountUseCase::new(
            users.clone(),
            sessions,
            tokens,
            clock.clone(),
            SESSION_TTL,
        )),
        get_current_account: Arc::new(GetCurrentAccountUseCase::new(users.clone())),
        check_access_account: Arc::new(CheckAccessAccountUseCase::new()),
    };
    let router = build_router(&deps).layer(from_fn_with_state(
        deps.authenticate_account.clone(),
        authenticate,
    ));
    (router, users, clock)
}
