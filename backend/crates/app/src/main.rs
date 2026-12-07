//! Composition root: the only place that names concrete `infra` types.
//!
//! Wiring order is strictly top-down:
//! config → infrastructure clients → migrations → seed → queries →
//! use cases → HTTP.

mod config;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use axum::middleware::from_fn_with_state;
use domain::account::{
    ClockGateway, PasswordHasherGateway, SessionRepository, SessionTokenGateway, UserRepository,
};
use domain::event::{EventQueries, EventRepository};
use domain::shared::unit_of_work::UnitOfWork;
use domain::storefront::StorefrontQueries;
use domain::system::SystemQueries;
use domain::ticket::{PaymentAttemptRepository, PaymentGateway, TicketQueries, TicketRepository};
use infra::gateway::argon2_password_hasher_gateway::Argon2PasswordHasherGateway;
use infra::gateway::random_session_token_gateway::RandomSessionTokenGateway;
use infra::gateway::simulated_payment_gateway::SimulatedPaymentGateway;
use infra::gateway::system_clock_gateway::SystemClockGateway;
use infra::http::middleware::auth::authenticate;
use infra::http::router::{HttpDeps, build_router};
use infra::persistence::pg_unit_of_work::PgUnitOfWork;
use infra::persistence::seed_runner::SqlSeedRunner;
use infra::queries::event::pg_event_queries::PgEventQueries;
use infra::queries::storefront::pg_storefront_queries::PgStorefrontQueries;
use infra::queries::system::pg_system_queries::PgSystemQueries;
use infra::queries::ticket::pg_ticket_queries::PgTicketQueries;
use infra::repository::account::pg_session_repository::PgSessionRepository;
use infra::repository::account::pg_user_repository::PgUserRepository;
use infra::repository::event::pg_event_repository::PgEventRepository;
use infra::repository::ticket::pg_payment_attempt_repository::PgPaymentAttemptRepository;
use infra::repository::ticket::pg_ticket_repository::PgTicketRepository;
use infra::worker::payment_answer_worker::run_payment_answer_worker;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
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
use usecase::ticket::apply_payment_answers::ApplyPaymentAnswersUseCase;
use usecase::ticket::purchase_ticket::PurchaseTicketUseCase;

use crate::config::{Command, Config};

/// Purchases of one event wait for each other on its row while holding a
/// connection, so the pool must cover a burst of them (the tests fire 30).
const POOL_CONNECTIONS: u32 = 20;
/// How often the worker looks for payment answers that fell due.
const PAYMENT_WORKER_INTERVAL: Duration = Duration::from_millis(500);
/// The most answers one worker run applies.
const PAYMENT_WORKER_BATCH: usize = 100;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    // 1. Configuration
    let config = Config::from_env_and_args()?;
    tracing::info!(command = ?config.command, seeds_dir = %config.seeds_dir.display(), "starting");

    // 2. Infrastructure clients
    let pool = PgPoolOptions::new()
        .max_connections(POOL_CONNECTIONS)
        .acquire_timeout(Duration::from_secs(3))
        .connect(&config.database_url)
        .await
        .context("cannot connect to the database")?;

    // 3. Schema (embedded, forward-only) and seed data (every start)
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .context("cannot run migrations")?;
    let report = SqlSeedRunner::new(pool.clone(), config.seeds_dir.clone())
        .run()
        .await
        .context("seed failed")?;
    tracing::info!(files = ?report.files_run, "seed finished");

    if config.command == Command::Seed {
        return Ok(());
    }

    serve(&config, pool).await
}

async fn serve(config: &Config, pool: PgPool) -> anyhow::Result<()> {
    // 4. Queries, repositories, gateways — as trait objects from here on
    let system_queries: Arc<dyn SystemQueries> = Arc::new(PgSystemQueries::new(pool.clone()));
    let users: Arc<dyn UserRepository> = Arc::new(PgUserRepository::new(pool.clone()));
    let sessions: Arc<dyn SessionRepository> = Arc::new(PgSessionRepository::new(pool.clone()));
    let unit_of_work: Arc<dyn UnitOfWork> = Arc::new(PgUnitOfWork::new(pool.clone()));
    let events: Arc<dyn EventRepository> = Arc::new(PgEventRepository::new(pool.clone()));
    let event_queries: Arc<dyn EventQueries> = Arc::new(PgEventQueries::new(pool.clone()));
    let tickets: Arc<dyn TicketRepository> = Arc::new(PgTicketRepository::new(pool.clone()));
    let ticket_queries: Arc<dyn TicketQueries> = Arc::new(PgTicketQueries::new(pool.clone()));
    let storefront_queries: Arc<dyn StorefrontQueries> =
        Arc::new(PgStorefrontQueries::new(pool.clone()));
    let attempts: Arc<dyn PaymentAttemptRepository> =
        Arc::new(PgPaymentAttemptRepository::new(pool));
    let gateway: Arc<dyn PaymentGateway> = Arc::new(SimulatedPaymentGateway::new());
    let hasher: Arc<dyn PasswordHasherGateway> = Arc::new(Argon2PasswordHasherGateway::new());
    let tokens: Arc<dyn SessionTokenGateway> = Arc::new(RandomSessionTokenGateway::new());
    let clock: Arc<dyn ClockGateway> = Arc::new(SystemClockGateway::new());
    let ttl = config.session_ttl;

    // 5. Use cases
    let deps = HttpDeps {
        check_health: Arc::new(CheckHealthUseCase::new(system_queries)),
        sign_up_account: Arc::new(SignUpAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            hasher.clone(),
            tokens.clone(),
            clock.clone(),
            ttl,
        )),
        log_in_account: Arc::new(LogInAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            hasher,
            tokens.clone(),
            clock.clone(),
            ttl,
        )),
        log_out_account: Arc::new(LogOutAccountUseCase::new(sessions.clone(), tokens.clone())),
        authenticate_account: Arc::new(AuthenticateAccountUseCase::new(
            users.clone(),
            sessions,
            tokens,
            clock.clone(),
            ttl,
        )),
        get_current_account: Arc::new(GetCurrentAccountUseCase::new(users)),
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
            unit_of_work.clone(),
            events.clone(),
            tickets.clone(),
            attempts.clone(),
            gateway,
            clock.clone(),
        )),
        browse_storefront_events: Arc::new(BrowseStorefrontEventsUseCase::new(
            storefront_queries.clone(),
        )),
        get_storefront_event: Arc::new(GetStorefrontEventUseCase::new(storefront_queries.clone())),
        get_my_tickets: Arc::new(GetMyTicketsUseCase::new(storefront_queries)),
    };
    let payment_answers = Arc::new(ApplyPaymentAnswersUseCase::new(
        unit_of_work.clone(),
        tickets.clone(),
        attempts,
        clock.clone(),
    ));

    // 6. HTTP
    let router = build_router(&deps)
        .layer(from_fn_with_state(
            deps.authenticate_account.clone(),
            authenticate,
        ))
        .layer(TraceLayer::new_for_http());

    let (stop_worker, worker_stopped) = watch::channel(false);
    let worker = tokio::spawn(run_payment_answer_worker(
        payment_answers,
        PAYMENT_WORKER_INTERVAL,
        PAYMENT_WORKER_BATCH,
        worker_stopped,
    ));

    let listener = TcpListener::bind(("0.0.0.0", config.port))
        .await
        .with_context(|| format!("cannot bind port {}", config.port))?;
    tracing::info!(port = config.port, "listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            // The worker stops with the server; a send fails only if it is
            // already gone.
            let _ = stop_worker.send(true);
        })
        .await
        .context("HTTP server failed")?;
    worker.await.context("payment answer worker failed")?;
    tracing::info!("shut down cleanly");
    Ok(())
}

/// Resolves on SIGTERM (`docker compose down`) or SIGINT (Ctrl+C).
async fn shutdown_signal() {
    let interrupt = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "cannot listen for SIGINT");
            std::future::pending::<()>().await;
        }
    };
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        () = interrupt => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
