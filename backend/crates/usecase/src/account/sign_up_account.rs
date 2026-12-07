use std::sync::Arc;
use std::time::Duration;

use domain::account::{
    AccountError, ClockGateway, Email, Password, PasswordHasherGateway, Session, SessionRepository,
    SessionToken, SessionTokenGateway, User, UserName, UserRepository,
};
use domain::shared::errors::AppError;
use serde::Serialize;

use super::get_current_account::UserOutput;

pub struct SignUpAccountInput {
    pub name: String,
    pub email: String,
    pub password: String,
}

/// Serializes as `{"user":{…}}`: the session travels in the cookie only.
#[derive(Debug, Serialize)]
pub struct SignUpAccountOutput {
    pub user: UserOutput,
    /// The secret for the session cookie.
    #[serde(skip)]
    pub session_token: SessionToken,
    /// How long the session lasts without use.
    #[serde(skip)]
    pub session_ttl: Duration,
}

/// Creates a participant account and logs it in.
pub struct SignUpAccountUseCase {
    user_repo: Arc<dyn UserRepository>,
    session_repo: Arc<dyn SessionRepository>,
    password_hasher: Arc<dyn PasswordHasherGateway>,
    token_gateway: Arc<dyn SessionTokenGateway>,
    clock: Arc<dyn ClockGateway>,
    session_ttl: Duration,
}

impl SignUpAccountUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        session_repo: Arc<dyn SessionRepository>,
        password_hasher: Arc<dyn PasswordHasherGateway>,
        token_gateway: Arc<dyn SessionTokenGateway>,
        clock: Arc<dyn ClockGateway>,
        session_ttl: Duration,
    ) -> Self {
        Self {
            user_repo,
            session_repo,
            password_hasher,
            token_gateway,
            clock,
            session_ttl,
        }
    }

    pub async fn execute(
        &self,
        input: SignUpAccountInput,
    ) -> Result<SignUpAccountOutput, AppError> {
        // Every field is checked before any is reported.
        let mut invalid = Vec::new();
        let name = checked(UserName::create(&input.name), &mut invalid)?;
        let email = checked(Email::create(&input.email), &mut invalid)?;
        let password = checked(Password::create(&input.password), &mut invalid)?;
        let (Some(name), Some(email), Some(password)) = (name, email, password) else {
            return Err(AccountError::Validation(invalid).into());
        };

        if self.user_repo.find_by_email(&email).await?.is_some() {
            return Err(AccountError::EmailTaken.into());
        }
        let password_hash = self.password_hasher.hash(&password).await?;
        let now = self.clock.now();
        let user = User::create(name, email, password_hash, now);
        // A concurrent sign-up with the same e-mail is rejected here.
        self.user_repo.save(&user).await?;

        let (session_token, token_hash) = self.token_gateway.issue()?;
        self.session_repo
            .save(&Session::create(token_hash, user.id(), now))
            .await?;

        Ok(SignUpAccountOutput {
            user: UserOutput::from(&user),
            session_token,
            session_ttl: self.session_ttl,
        })
    }
}

/// Keeps a valid value, or collects the field errors of an invalid one.
fn checked<T>(
    result: Result<T, AccountError>,
    invalid: &mut Vec<(&'static str, &'static str)>,
) -> Result<Option<T>, AccountError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(AccountError::Validation(fields)) => {
            invalid.extend(fields);
            Ok(None)
        }
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    use domain::account::Role;
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::gateway::in_memory_password_hasher_gateway::InMemoryPasswordHasherGateway;
    use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
    use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;
    use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;

    use super::*;

    const WEEK: Duration = Duration::from_secs(604_800);

    struct Fixture {
        users: Arc<InMemoryUserRepository>,
        sessions: Arc<InMemorySessionRepository>,
        tokens: Arc<InMemorySessionTokenGateway>,
        use_case: SignUpAccountUseCase,
    }

    fn fixture() -> Fixture {
        let users = Arc::new(InMemoryUserRepository::new());
        let sessions = Arc::new(InMemorySessionRepository::new());
        let tokens = Arc::new(InMemorySessionTokenGateway::new());
        let use_case = SignUpAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            Arc::new(InMemoryPasswordHasherGateway::new()),
            tokens.clone(),
            Arc::new(FixedClockGateway::starting_now()),
            WEEK,
        );
        Fixture {
            users,
            sessions,
            tokens,
            use_case,
        }
    }

    fn input(name: &str, email: &str, password: &str) -> SignUpAccountInput {
        SignUpAccountInput {
            name: name.to_owned(),
            email: email.to_owned(),
            password: password.to_owned(),
        }
    }

    #[tokio::test]
    async fn sign_up_creates_participant_and_session() {
        let f = fixture();

        let output = f
            .use_case
            .execute(input(" Ana Souza ", "Ana@Example.com", "segredo123"))
            .await
            .unwrap();

        assert_eq!(output.user.name, "Ana Souza");
        assert_eq!(output.user.email, "ana@example.com");
        assert_eq!(output.user.role, "participant");
        assert_eq!(output.session_ttl, WEEK);
        let email = Email::create("ana@example.com").unwrap();
        let saved = f.users.find_by_email(&email).await.unwrap().unwrap();
        assert_eq!(saved.role(), Role::Participant);
        assert_ne!(saved.password_hash().as_str(), "segredo123");
        let token_hash = f.tokens.hash(&output.session_token);
        let session = f.sessions.find_by_id(&token_hash).await.unwrap().unwrap();
        assert_eq!(session.user_id(), saved.id());
    }

    #[tokio::test]
    async fn sign_up_reports_every_invalid_field() {
        let f = fixture();

        let err = f
            .use_case
            .execute(input("", "ana", "1234567"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "validation_failed");
        assert_eq!(
            err.fields(),
            [
                ("name", "name_required"),
                ("email", "invalid_email"),
                ("password", "password_too_short"),
            ]
        );
        assert_eq!(f.users.count(), 0);
        assert_eq!(f.sessions.count(), 0);
    }

    #[tokio::test]
    async fn sign_up_reports_only_the_failing_field() {
        let f = fixture();

        let err = f
            .use_case
            .execute(input("  ", "ana@x.com", "segredo123"))
            .await
            .unwrap_err();

        assert_eq!(err.fields(), [("name", "name_required")]);
    }

    #[tokio::test]
    async fn sign_up_rejects_taken_email_in_any_case() {
        let f = fixture();
        f.use_case
            .execute(input("Ana Souza", "ana@x.com", "segredo123"))
            .await
            .unwrap();

        let err = f
            .use_case
            .execute(input("Outra Pessoa", "ANA@x.com", "segredo123"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "email_taken");
        assert_eq!(f.users.count(), 1);
        assert_eq!(f.sessions.count(), 1);
    }
}
