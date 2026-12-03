use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::session_entity::Session;
use super::session_token_vo::SessionTokenHash;
use crate::shared::errors::AppError;

/// Write-side port for sessions, identified by the hash of their token.
#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn find_by_id(&self, token_hash: &SessionTokenHash) -> Result<Option<Session>, AppError>;
    /// Upsert by token hash.
    async fn save(&self, session: &Session) -> Result<(), AppError>;
    /// A missing session is not an error.
    async fn delete(&self, token_hash: &SessionTokenHash) -> Result<(), AppError>;
    /// Removes every session last used at or before `before`.
    async fn delete_expired(&self, before: DateTime<Utc>) -> Result<(), AppError>;
}
