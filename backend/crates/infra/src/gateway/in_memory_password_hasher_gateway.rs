use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use domain::account::{Password, PasswordHash, PasswordHasherGateway};
use domain::shared::errors::AppError;

const MARKER: &str = "fake$";

/// Test fake: a reversible marker instead of a slow hash, so tests do not pay
/// argon2's cost. Counts the dummy verifications it was asked for.
#[derive(Default)]
pub struct InMemoryPasswordHasherGateway {
    dummy_verifications: AtomicUsize,
}

impl InMemoryPasswordHasherGateway {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn dummy_verifications(&self) -> usize {
        self.dummy_verifications.load(Ordering::SeqCst)
    }

    fn marked(password: &Password) -> String {
        format!("{MARKER}{}", password.expose())
    }
}

#[async_trait]
impl PasswordHasherGateway for InMemoryPasswordHasherGateway {
    async fn hash(&self, password: &Password) -> Result<PasswordHash, AppError> {
        Ok(PasswordHash::create(Self::marked(password))?)
    }

    async fn verify(&self, password: &Password, hash: &PasswordHash) -> Result<bool, AppError> {
        Ok(hash.as_str() == Self::marked(password))
    }

    async fn verify_dummy(&self, _password: &Password) -> Result<(), AppError> {
        self.dummy_verifications.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}
