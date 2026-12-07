//! The application as `app/src/main.rs` assembles it, over the in-memory
//! fakes. Shared by the HTTP integration tests.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::middleware::from_fn_with_state;
use chrono::TimeDelta;
use domain::system::DatabaseStatus;
use domain::ticket::PaymentDecision;
use infra::gateway::fixed_clock_gateway::FixedClockGateway;
use infra::gateway::fixed_payment_gateway::FixedPaymentGateway;
use infra::gateway::in_memory_password_hasher_gateway::InMemoryPasswordHasherGateway;
use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
use infra::http::middleware::auth::authenticate;
use infra::http::router::{HttpDeps, build_router};
use infra::persistence::in_memory_unit_of_work::InMemoryUnitOfWork;
use infra::queries::event::in_memory_event_queries::InMemoryEventQueries;
use infra::queries::storefront::in_memory_storefront_queries::InMemoryStorefrontQueries;
use infra::queries::system::in_memory_system_queries::InMemorySystemQueries;
use infra::queries::ticket::in_memory_ticket_queries::InMemoryTicketQueries;
use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;
use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;
use infra::repository::event::in_memory_event_repository::InMemoryEventRepository;
use infra::repository::ticket::in_memory_payment_attempt_repository::InMemoryPaymentAttemptRepository;
use infra::repository::ticket::in_memory_ticket_repository::InMemoryTicketRepository;
use usecase::account::authenticate_account::AuthenticateAccountUseCase;
use usecase::account::check_access_account::CheckAccessAccountUseCase;
use usecase::account::get_current_account::GetCurrentAccountUseCase;
use usecase::account::log_in_account::LogInAccountUseCase;
use usecase::account::log_out_account::LogOutAccountUseCase;
use usecase::account::sign_up_account::SignUpAccountUseCase;
use usecase::event::cancel_event::CancelEventUseCase;
use usecase::event::create_event::CreateEventUseCase;
use usecase::event::edit_event::EditEventUseCase;
use usecase::event::get_owned_event::GetOwnedEventUseCase;
use usecase::event::list_owned_events::ListOwnedEventsUseCase;
use usecase::event::publish_event::PublishEventUseCase;
use usecase::storefront::browse_storefront_events::BrowseStorefrontEventsUseCase;
use usecase::storefront::get_my_tickets::GetMyTicketsUseCase;
use usecase::storefront::get_storefront_event::GetStorefrontEventUseCase;
use usecase::system::check_health::CheckHealthUseCase;
use usecase::ticket::purchase_ticket::PurchaseTicketUseCase;

pub const SESSION_TTL: Duration = Duration::from_secs(604_800);

/// The router, with the account store, the clock, the event store and the
/// ticket store behind it.
pub type Parts = (
    Router,
    Arc<InMemoryUserRepository>,
    Arc<FixedClockGateway>,
    Arc<InMemoryEventRepository>,
    Arc<InMemoryTicketRepository>,
);

pub fn assemble(status: DatabaseStatus) -> Parts {
    let users = Arc::new(InMemoryUserRepository::new());
    let sessions = Arc::new(InMemorySessionRepository::new());
    let hasher = Arc::new(InMemoryPasswordHasherGateway::new());
    let tokens = Arc::new(InMemorySessionTokenGateway::new());
    let clock = Arc::new(FixedClockGateway::starting_now());
    let unit_of_work = Arc::new(InMemoryUnitOfWork::new());
    let events = Arc::new(InMemoryEventRepository::new());
    let event_queries = Arc::new(InMemoryEventQueries::new(events.clone()));
    let tickets = Arc::new(InMemoryTicketRepository::new());
    let ticket_queries = Arc::new(InMemoryTicketQueries::new(tickets.clone()));
    let storefront_queries = Arc::new(InMemoryStorefrontQueries::new(
        events.clone(),
        tickets.clone(),
    ));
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
        create_event: Arc::new(CreateEventUseCase::new(
            unit_of_work.clone(),
            events.clone(),
            clock.clone(),
        )),
        edit_event: Arc::new(EditEventUseCase::new(
            unit_of_work.clone(),
            events.clone(),
            tickets.clone(),
            clock.clone(),
        )),
        publish_event: Arc::new(PublishEventUseCase::new(
            unit_of_work.clone(),
            events.clone(),
            tickets.clone(),
            clock.clone(),
        )),
        cancel_event: Arc::new(CancelEventUseCase::new(
            unit_of_work.clone(),
            events.clone(),
            tickets.clone(),
            clock.clone(),
        )),
        get_owned_event: Arc::new(GetOwnedEventUseCase::new(
            event_queries.clone(),
            ticket_queries,
        )),
        list_owned_events: Arc::new(ListOwnedEventsUseCase::new(event_queries)),
        purchase_ticket: Arc::new(PurchaseTicketUseCase::new(
            unit_of_work,
            events.clone(),
            tickets.clone(),
            Arc::new(InMemoryPaymentAttemptRepository::new()),
            Arc::new(FixedPaymentGateway::new(
                PaymentDecision::Approve,
                TimeDelta::seconds(3),
            )),
            clock.clone(),
        )),
        browse_storefront_events: Arc::new(BrowseStorefrontEventsUseCase::new(
            storefront_queries.clone(),
        )),
        get_storefront_event: Arc::new(GetStorefrontEventUseCase::new(storefront_queries.clone())),
        get_my_tickets: Arc::new(GetMyTicketsUseCase::new(storefront_queries)),
    };
    let router = build_router(&deps).layer(from_fn_with_state(
        deps.authenticate_account.clone(),
        authenticate,
    ));
    (router, users, clock, events, tickets)
}
