use async_trait::async_trait;
use domain::account::{AccountError, Email, User, UserId, UserRepository};
use domain::shared::errors::AppError;
use sqlx::PgPool;

use super::user_row::UserRow;
use crate::persistence::db_error::db_error;

/// The unique index that makes e-mails unique (migration F02).
const EMAIL_INDEX: &str = "users_email_key";

const FIND_BY_ID: &str =
    "SELECT id, name, email, role, password_hash, created_at FROM users WHERE id = $1";

const FIND_BY_EMAIL: &str =
    "SELECT id, name, email, role, password_hash, created_at FROM users WHERE email = $1";

const UPSERT: &str = "INSERT INTO users (id, name, email, role, password_hash, created_at) \
     VALUES ($1, $2, $3, $4, $5, $6) \
     ON CONFLICT (id) DO UPDATE \
     SET name = EXCLUDED.name, email = EXCLUDED.email, role = EXCLUDED.role, \
         password_hash = EXCLUDED.password_hash";

pub struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl UserRepository for PgUserRepository {
    async fn find_by_id(&self, id: UserId) -> Result<Option<User>, AppError> {
        let row = sqlx::query_as::<_, UserRow>(FIND_BY_ID)
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(User::try_from).transpose()?)
    }

    async fn find_by_email(&self, email: &Email) -> Result<Option<User>, AppError> {
        let row = sqlx::query_as::<_, UserRow>(FIND_BY_EMAIL)
            .bind(email.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(row.map(User::try_from).transpose()?)
    }

    async fn save(&self, user: &User) -> Result<(), AppError> {
        sqlx::query(UPSERT)
            .bind(user.id().as_uuid())
            .bind(user.name().as_str())
            .bind(user.email().as_str())
            .bind(user.role().as_str())
            .bind(user.password_hash().as_str())
            .bind(user.created_at())
            .execute(&self.pool)
            .await
            .map_err(save_error)?;
        Ok(())
    }

    async fn delete(&self, id: UserId) -> Result<(), AppError> {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(id.as_uuid())
            .execute(&self.pool)
            .await
            .map_err(db_error)?;
        Ok(())
    }
}

/// Two sign-ups can pass the use case's check at once; the index decides.
fn save_error(err: sqlx::Error) -> AppError {
    let email_taken = err
        .as_database_error()
        .and_then(|db| db.constraint())
        .is_some_and(|constraint| constraint == EMAIL_INDEX);
    if email_taken {
        AccountError::EmailTaken.into()
    } else {
        db_error(err)
    }
}
