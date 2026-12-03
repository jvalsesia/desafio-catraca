use std::time::Duration;

use async_trait::async_trait;
use domain::shared::errors::AppError;
use domain::system::{DatabaseStatus, SystemQueries};
use sqlx::PgPool;

/// How long the database has to answer `SELECT 1` before it counts as down.
const PING_TIMEOUT: Duration = Duration::from_secs(2);

pub struct PgSystemQueries {
    pool: PgPool,
}

impl PgSystemQueries {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SystemQueries for PgSystemQueries {
    async fn database_status(&self) -> Result<DatabaseStatus, AppError> {
        let ping = sqlx::query("SELECT 1").execute(&self.pool);
        match tokio::time::timeout(PING_TIMEOUT, ping).await {
            Ok(Ok(_)) => Ok(DatabaseStatus::Up),
            Ok(Err(err)) => {
                tracing::warn!(error = %err, "database ping failed");
                Ok(DatabaseStatus::Down)
            }
            Err(_) => {
                tracing::warn!("database ping timed out");
                Ok(DatabaseStatus::Down)
            }
        }
    }
}
