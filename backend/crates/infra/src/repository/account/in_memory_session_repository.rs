use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::account::{Session, SessionRepository, SessionTokenHash};
use domain::shared::errors::AppError;

/// Test fake: sessions in a map keyed by token hash.
#[derive(Default)]
pub struct InMemorySessionRepository {
    sessions: Mutex<HashMap<SessionTokenHash, Session>>,
}

impl InMemorySessionRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<SessionTokenHash, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl SessionRepository for InMemorySessionRepository {
    async fn find_by_id(&self, token_hash: &SessionTokenHash) -> Result<Option<Session>, AppError> {
        Ok(self.lock().get(token_hash).cloned())
    }

    async fn save(&self, session: &Session) -> Result<(), AppError> {
        self.lock()
            .insert(session.token_hash().clone(), session.clone());
        Ok(())
    }

    async fn delete(&self, token_hash: &SessionTokenHash) -> Result<(), AppError> {
        self.lock().remove(token_hash);
        Ok(())
    }

    async fn delete_expired(&self, before: DateTime<Utc>) -> Result<(), AppError> {
        self.lock()
            .retain(|_, session| session.last_seen_at() > before);
        Ok(())
    }
}
