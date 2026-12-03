use async_trait::async_trait;

use super::email_vo::Email;
use super::user_entity::{User, UserId};
use crate::shared::errors::AppError;

/// Write-side port for accounts.
#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn find_by_id(&self, id: UserId) -> Result<Option<User>, AppError>;
    /// E-mails are stored lowercased, so the lookup is case-insensitive.
    async fn find_by_email(&self, email: &Email) -> Result<Option<User>, AppError>;
    /// Upsert by id. Another account holding the same e-mail is
    /// [`AccountError::EmailTaken`](super::AccountError::EmailTaken).
    async fn save(&self, user: &User) -> Result<(), AppError>;
    /// Removes the account and its sessions. A missing id is not an error.
    async fn delete(&self, id: UserId) -> Result<(), AppError>;
}
