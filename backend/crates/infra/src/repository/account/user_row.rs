use chrono::{DateTime, Utc};
use domain::account::{AccountError, Email, PasswordHash, Role, User, UserId, UserName};
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct UserRow {
    id: Uuid,
    name: String,
    email: String,
    role: String,
    password_hash: String,
    created_at: DateTime<Utc>,
}

impl TryFrom<UserRow> for User {
    type Error = AccountError;

    fn try_from(row: UserRow) -> Result<Self, Self::Error> {
        Ok(Self::restore(
            UserId::from_uuid(row.id),
            UserName::from_trusted(row.name),
            Email::from_trusted(row.email),
            Role::create(&row.role)?,
            PasswordHash::from_trusted(row.password_hash),
            row.created_at,
        ))
    }
}
