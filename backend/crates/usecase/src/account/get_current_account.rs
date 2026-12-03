use std::sync::Arc;

use domain::account::{AccountError, Actor, User, UserRepository};
use domain::shared::errors::AppError;
use serde::Serialize;

/// An account as the API shows it. Never carries the password hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserOutput {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: &'static str,
}

impl From<&User> for UserOutput {
    fn from(user: &User) -> Self {
        Self {
            id: user.id().to_string(),
            name: user.name().as_str().to_owned(),
            email: user.email().as_str().to_owned(),
            role: user.role().as_str(),
        }
    }
}

pub struct GetCurrentAccountInput {
    pub actor: Actor,
}

/// `{"user":{…}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GetCurrentAccountOutput {
    pub user: UserOutput,
}

/// The account behind the current session.
pub struct GetCurrentAccountUseCase {
    user_repo: Arc<dyn UserRepository>,
}

impl GetCurrentAccountUseCase {
    pub fn new(user_repo: Arc<dyn UserRepository>) -> Self {
        Self { user_repo }
    }

    pub async fn execute(
        &self,
        input: GetCurrentAccountInput,
    ) -> Result<GetCurrentAccountOutput, AppError> {
        let user = self
            .user_repo
            .find_by_id(input.actor.user_id())
            .await?
            .ok_or(AccountError::Unauthorized)?;
        Ok(GetCurrentAccountOutput {
            user: UserOutput::from(&user),
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{Email, PasswordHash, Role, UserId, UserName};
    use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;

    use super::*;

    fn ana() -> User {
        User::restore(
            UserId::generate(),
            UserName::from_trusted("Ana Souza".to_owned()),
            Email::from_trusted("ana@x.com".to_owned()),
            Role::Participant,
            PasswordHash::from_trusted("fake$segredo123".to_owned()),
            Default::default(),
        )
    }

    #[tokio::test]
    async fn get_current_account_returns_the_actor_s_account() {
        let users = Arc::new(InMemoryUserRepository::new());
        let user = ana();
        users.save(&user).await.unwrap();
        let use_case = GetCurrentAccountUseCase::new(users);
        let actor = Actor::create(user.id(), user.role());

        let output = use_case
            .execute(GetCurrentAccountInput { actor })
            .await
            .unwrap()
            .user;

        assert_eq!(output.id, user.id().to_string());
        assert_eq!(output.name, "Ana Souza");
        assert_eq!(output.email, "ana@x.com");
        assert_eq!(output.role, "participant");
    }

    #[tokio::test]
    async fn get_current_account_without_a_stored_user_is_unauthorized() {
        let use_case = GetCurrentAccountUseCase::new(Arc::new(InMemoryUserRepository::new()));
        let actor = Actor::create(UserId::generate(), Role::Participant);

        let err = use_case
            .execute(GetCurrentAccountInput { actor })
            .await
            .unwrap_err();

        assert_eq!(err.code(), "unauthorized");
    }
}
