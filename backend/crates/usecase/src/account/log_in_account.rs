use std::sync::Arc;
use std::time::Duration;

use domain::account::{
    AccountError, ClockGateway, Email, Password, PasswordHasherGateway, Session, SessionRepository,
    SessionToken, SessionTokenGateway, UserRepository,
};
use domain::shared::errors::AppError;
use serde::Serialize;

use super::get_current_account::UserOutput;

pub struct LogInAccountInput {
    pub email: String,
    pub password: String,
}

/// Serializes as `{"user":{…}}`: the session travels in the cookie only.
#[derive(Debug, Serialize)]
pub struct LogInAccountOutput {
    pub user: UserOutput,
    /// The secret for the session cookie.
    #[serde(skip)]
    pub session_token: SessionToken,
    /// How long the session lasts without use.
    #[serde(skip)]
    pub session_ttl: Duration,
}

/// Opens a session for the account matching an e-mail and a password.
///
/// Login does not report field errors: whatever does not match gets the same
/// `invalid_credentials`.
pub struct LogInAccountUseCase {
    user_repo: Arc<dyn UserRepository>,
    session_repo: Arc<dyn SessionRepository>,
    password_hasher: Arc<dyn PasswordHasherGateway>,
    token_gateway: Arc<dyn SessionTokenGateway>,
    clock: Arc<dyn ClockGateway>,
    session_ttl: Duration,
}

impl LogInAccountUseCase {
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

    pub async fn execute(&self, input: LogInAccountInput) -> Result<LogInAccountOutput, AppError> {
        let now = self.clock.now();
        self.session_repo
            .delete_expired(Session::expiry_cutoff(now, self.session_ttl))
            .await?;

        // No account can have a password outside the accepted bounds.
        let Ok(password) = Password::create(&input.password) else {
            return Err(AccountError::InvalidCredentials.into());
        };
        let user = match Email::create(&input.email) {
            Ok(email) => self.user_repo.find_by_email(&email).await?,
            Err(_) => None,
        };
        let Some(user) = user else {
            self.password_hasher.verify_dummy(&password).await?;
            return Err(AccountError::InvalidCredentials.into());
        };
        if !self
            .password_hasher
            .verify(&password, user.password_hash())
            .await?
        {
            return Err(AccountError::InvalidCredentials.into());
        }

        let (session_token, token_hash) = self.token_gateway.issue()?;
        self.session_repo
            .save(&Session::create(token_hash, user.id(), now))
            .await?;

        Ok(LogInAccountOutput {
            user: UserOutput::from(&user),
            session_token,
            session_ttl: self.session_ttl,
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{PasswordHash, SessionTokenHash, User, UserId, UserName};
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::gateway::in_memory_password_hasher_gateway::InMemoryPasswordHasherGateway;
    use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
    use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;
    use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;

    use super::*;

    const WEEK: Duration = Duration::from_secs(604_800);

    struct Fixture {
        sessions: Arc<InMemorySessionRepository>,
        hasher: Arc<InMemoryPasswordHasherGateway>,
        clock: Arc<FixedClockGateway>,
        use_case: LogInAccountUseCase,
    }

    /// One account: `ana@x.com` / `segredo123`.
    async fn fixture() -> Fixture {
        let users = Arc::new(InMemoryUserRepository::new());
        let sessions = Arc::new(InMemorySessionRepository::new());
        let hasher = Arc::new(InMemoryPasswordHasherGateway::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
        let ana = User::create(
            UserName::from_trusted("Ana Souza".to_owned()),
            Email::from_trusted("ana@x.com".to_owned()),
            PasswordHash::from_trusted("fake$segredo123".to_owned()),
            clock.now(),
        );
        users.save(&ana).await.unwrap();
        let use_case = LogInAccountUseCase::new(
            users,
            sessions.clone(),
            hasher.clone(),
            Arc::new(InMemorySessionTokenGateway::new()),
            clock.clone(),
            WEEK,
        );
        Fixture {
            sessions,
            hasher,
            clock,
            use_case,
        }
    }

    fn input(email: &str, password: &str) -> LogInAccountInput {
        LogInAccountInput {
            email: email.to_owned(),
            password: password.to_owned(),
        }
    }

    #[tokio::test]
    async fn log_in_accepts_case_insensitive_email() {
        let f = fixture().await;

        let output = f
            .use_case
            .execute(input("  Ana@X.com ", "segredo123"))
            .await
            .unwrap();

        assert_eq!(output.user.email, "ana@x.com");
        assert_eq!(output.session_ttl, WEEK);
        assert_eq!(f.sessions.count(), 1);
        assert_eq!(f.hasher.dummy_verifications(), 0);
    }

    #[tokio::test]
    async fn log_in_wrong_password_is_invalid_credentials() {
        let f = fixture().await;

        for password in ["senha-errada", "curta", ""] {
            let err = f
                .use_case
                .execute(input("ana@x.com", password))
                .await
                .unwrap_err();

            assert_eq!(err.code(), "invalid_credentials", "{password:?}");
            assert!(err.fields().is_empty());
        }
        assert_eq!(f.sessions.count(), 0);
    }

    #[tokio::test]
    async fn log_in_unknown_email_runs_dummy_verify() {
        let f = fixture().await;

        let err = f
            .use_case
            .execute(input("ninguem@x.com", "segredo123"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "invalid_credentials");
        assert_eq!(f.hasher.dummy_verifications(), 1);
        assert_eq!(f.sessions.count(), 0);
    }

    #[tokio::test]
    async fn log_in_malformed_email_is_invalid_credentials() {
        let f = fixture().await;

        let err = f
            .use_case
            .execute(input("ana", "segredo123"))
            .await
            .unwrap_err();

        assert_eq!(err.code(), "invalid_credentials");
        assert_eq!(f.hasher.dummy_verifications(), 1);
    }

    #[tokio::test]
    async fn log_in_deletes_expired_sessions() {
        let f = fixture().await;
        let stale = Session::create(
            SessionTokenHash::from_trusted("stale".to_owned()),
            UserId::generate(),
            f.clock.now(),
        );
        f.sessions.save(&stale).await.unwrap();
        f.clock.advance(WEEK);

        f.use_case
            .execute(input("ana@x.com", "segredo123"))
            .await
            .unwrap();

        assert!(
            f.sessions
                .find_by_id(stale.token_hash())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(f.sessions.count(), 1);
    }
}
