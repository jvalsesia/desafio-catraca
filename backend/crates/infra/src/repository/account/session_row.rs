use chrono::{DateTime, Utc};
use domain::account::{Session, SessionTokenHash, UserId};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct SessionRow {
    token_hash: String,
    user_id: Uuid,
    created_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
}

impl From<SessionRow> for Session {
    fn from(row: SessionRow) -> Self {
        Self::restore(
            SessionTokenHash::from_trusted(row.token_hash),
            UserId::from_uuid(row.user_id),
            row.created_at,
            row.last_seen_at,
        )
    }
}
