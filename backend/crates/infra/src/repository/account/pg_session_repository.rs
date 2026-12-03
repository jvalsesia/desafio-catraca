use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::account::{Session, SessionRepository, SessionTokenHash};
use domain::shared::errors::AppError;
use sqlx::PgPool;

use super::session_row::SessionRow;
use crate::persistence::db_error::db_error;

const FIND_BY_ID: &str =
    "SELECT token_hash, user_id, created_at, last_seen_at FROM sessions WHERE token_hash = $1";

const UPSERT: &str = "INSERT INTO sessions (token_hash, user_id, created_at, last_seen_at) \
     VALUES ($1, $2, $3, $4) \
     ON CONFLICT (token_hash) DO UPDATE \
     SET user_id = EXCLUDED.user_id, last_seen_at = EXCLUDED.last_seen_at";

pub struct PgSessionRepository {
    pool: PgPool,
}

impl PgSessionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for PgSessionRepository {
    async fn find_by_id(&self, token_hash: &SessionTokenHash) -> Result<Option<Session>, AppError> {
        let row = sqlx::query_as::<_, SessionRow>(FIND_BY_ID)
            .bind(token_hash.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(Session::from))
    }

    async fn save(&self, session: &Session) -> Result<(), AppError> {
        sqlx::query(UPSERT)
            .bind(session.token_hash().as_str())
            .bind(session.user_id().as_uuid())
            .bind(session.created_at())
            .bind(session.last_seen_at())
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete(&self, token_hash: &SessionTokenHash) -> Result<(), AppError> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash.as_str())
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }

    async fn delete_expired(&self, before: DateTime<Utc>) -> Result<(), AppError> {
        sqlx::query("DELETE FROM sessions WHERE last_seen_at <= $1")
            .bind(before)
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }
}
