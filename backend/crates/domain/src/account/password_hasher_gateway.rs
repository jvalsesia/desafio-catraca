use async_trait::async_trait;

use super::password_hash_vo::PasswordHash;
use super::password_vo::Password;
use crate::shared::errors::AppError;

/// Slow, salted password hashing.
#[async_trait]
pub trait PasswordHasherGateway: Send + Sync {
    async fn hash(&self, password: &Password) -> Result<PasswordHash, AppError>;
    async fn verify(&self, password: &Password, hash: &PasswordHash) -> Result<bool, AppError>;
    /// Spends the time of one verification when there is no account to check,
    /// so the response time does not reveal whether an e-mail exists.
    async fn verify_dummy(&self, password: &Password) -> Result<(), AppError>;
}
