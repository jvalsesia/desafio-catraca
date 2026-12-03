//! Composition root: the only place that names concrete `infra` types.
//!
//! Wiring order is strictly top-down:
//! config → infrastructure clients → migrations → seed → queries →
//! use cases → HTTP.

mod config;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use domain::system::SystemQueries;
use infra::http::router::{HttpDeps, build_router};
use infra::persistence::seed_runner::SqlSeedRunner;
use infra::queries::system::pg_system_queries::PgSystemQueries;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use usecase::system::check_health::CheckHealthUseCase;

use crate::config::{Command, Config};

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
        .max_connections(10)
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
    // 4. Queries — as trait objects from here on
    let system_queries: Arc<dyn SystemQueries> = Arc::new(PgSystemQueries::new(pool));

    // 5. Use cases
    let deps = HttpDeps {
        check_health: Arc::new(CheckHealthUseCase::new(system_queries)),
    };

    // 6. HTTP
    let router = build_router(&deps).layer(TraceLayer::new_for_http());

    let listener = TcpListener::bind(("0.0.0.0", config.port))
        .await
        .with_context(|| format!("cannot bind port {}", config.port))?;
    tracing::info!(port = config.port, "listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("HTTP server failed")?;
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
