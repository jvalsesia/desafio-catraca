use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use domain::account::{AccountError, Email, User, UserId, UserRepository};
use domain::shared::errors::AppError;

/// Test fake: accounts in a map, with the same e-mail uniqueness as the
/// database. Sessions live in their own fake, so `delete` does not cascade.
#[derive(Default)]
pub struct InMemoryUserRepository {
    users: Mutex<HashMap<UserId, User>>,
}

impl InMemoryUserRepository {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<UserId, User>> {
        self.users.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl UserRepository for InMemoryUserRepository {
    async fn find_by_id(&self, id: UserId) -> Result<Option<User>, AppError> {
        Ok(self.lock().get(&id).cloned())
    }

    async fn find_by_email(&self, email: &Email) -> Result<Option<User>, AppError> {
        Ok(self
            .lock()
            .values()
            .find(|user| user.email() == email)
            .cloned())
    }

    async fn save(&self, user: &User) -> Result<(), AppError> {
        let mut users = self.lock();
        let taken = users
            .values()
            .any(|other| other.id() != user.id() && other.email() == user.email());
        if taken {
            return Err(AccountError::EmailTaken.into());
        }
        users.insert(user.id(), user.clone());
        Ok(())
    }

    async fn delete(&self, id: UserId) -> Result<(), AppError> {
        self.lock().remove(&id);
        Ok(())
    }
}
