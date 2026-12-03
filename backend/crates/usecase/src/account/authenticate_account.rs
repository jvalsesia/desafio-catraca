use std::sync::Arc;
use std::time::Duration;

use domain::account::{
    Actor, ClockGateway, SessionRepository, SessionToken, SessionTokenGateway, UserRepository,
};
use domain::shared::errors::AppError;

pub struct AuthenticateAccountInput {
    /// The value of the session cookie.
    pub session_token: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AuthenticateAccountOutput {
    /// `None` for an unknown, expired or orphan session.
    pub actor: Option<Actor>,
    /// This use restarted the session's lifetime, so the cookie should be sent
    /// again to live as long as the session does.
    pub session_touched: bool,
    /// How long the session lasts without use.
    pub session_ttl: Duration,
}

/// Turns a session token into the actor of the request, sliding the session's
/// expiry forward.
pub struct AuthenticateAccountUseCase {
    user_repo: Arc<dyn UserRepository>,
    session_repo: Arc<dyn SessionRepository>,
    token_gateway: Arc<dyn SessionTokenGateway>,
    clock: Arc<dyn ClockGateway>,
    session_ttl: Duration,
}

impl AuthenticateAccountUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        session_repo: Arc<dyn SessionRepository>,
        token_gateway: Arc<dyn SessionTokenGateway>,
        clock: Arc<dyn ClockGateway>,
        session_ttl: Duration,
    ) -> Self {
        Self {
            user_repo,
            session_repo,
            token_gateway,
            clock,
            session_ttl,
        }
    }

    pub async fn execute(
        &self,
        input: AuthenticateAccountInput,
    ) -> Result<AuthenticateAccountOutput, AppError> {
        let anonymous = AuthenticateAccountOutput {
            actor: None,
            session_touched: false,
            session_ttl: self.session_ttl,
        };
        let Ok(token) = SessionToken::create(&input.session_token) else {
            return Ok(anonymous);
        };
        let token_hash = self.token_gateway.hash(&token);
        let Some(mut session) = self.session_repo.find_by_id(&token_hash).await? else {
            return Ok(anonymous);
        };
        let now = self.clock.now();
        if session.is_expired(now, self.session_ttl) {
            self.session_repo.delete(&token_hash).await?;
            return Ok(anonymous);
        }
        let Some(user) = self.user_repo.find_by_id(session.user_id()).await? else {
            return Ok(anonymous);
        };
        let session_touched = session.needs_touch(now, self.session_ttl);
        if session_touched {
            session.touch(now);
            self.session_repo.save(&session).await?;
        }

        Ok(AuthenticateAccountOutput {
            actor: Some(Actor::create(user.id(), user.role())),
            session_touched,
            ..anonymous
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{
        Email, PasswordHash, Role, Session, SessionTokenHash, User, UserId, UserName,
    };
    use infra::gateway::fixed_clock_gateway::FixedClockGateway;
    use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
    use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;
    use infra::repository::account::in_memory_user_repository::InMemoryUserRepository;

    use super::*;

    const WEEK: Duration = Duration::from_secs(604_800);

    struct Fixture {
        users: Arc<InMemoryUserRepository>,
        sessions: Arc<InMemorySessionRepository>,
        clock: Arc<FixedClockGateway>,
        user_id: UserId,
        token: String,
        token_hash: SessionTokenHash,
        use_case: AuthenticateAccountUseCase,
    }

    /// A participant with one session opened "now".
    async fn fixture(ttl: Duration) -> Fixture {
        let users = Arc::new(InMemoryUserRepository::new());
        let sessions = Arc::new(InMemorySessionRepository::new());
        let tokens = Arc::new(InMemorySessionTokenGateway::new());
        let clock = Arc::new(FixedClockGateway::starting_now());
        let user = User::create(
            UserName::from_trusted("Ana Souza".to_owned()),
            Email::from_trusted("ana@x.com".to_owned()),
            PasswordHash::from_trusted("fake$segredo123".to_owned()),
            clock.now(),
        );
        users.save(&user).await.unwrap();
        let (token, token_hash) = tokens.issue().unwrap();
        let session = Session::create(token_hash.clone(), user.id(), clock.now());
        sessions.save(&session).await.unwrap();
        let use_case = AuthenticateAccountUseCase::new(
            users.clone(),
            sessions.clone(),
            tokens,
            clock.clone(),
            ttl,
        );
        Fixture {
            users,
            sessions,
            clock,
            user_id: user.id(),
            token: token.expose().to_owned(),
            token_hash,
            use_case,
        }
    }

    async fn authenticate(f: &Fixture, token: &str) -> AuthenticateAccountOutput {
        let input = AuthenticateAccountInput {
            session_token: token.to_owned(),
        };
        f.use_case.execute(input).await.unwrap()
    }

    #[tokio::test]
    async fn authenticate_returns_the_actor_of_a_live_session() {
        let f = fixture(WEEK).await;

        let output = authenticate(&f, &f.token).await;

        assert_eq!(
            output.actor,
            Some(Actor::create(f.user_id, Role::Participant))
        );
        assert!(!output.session_touched);
    }

    #[tokio::test]
    async fn authenticate_returns_none_for_unknown_or_expired_token() {
        let f = fixture(WEEK).await;
        assert_eq!(authenticate(&f, "unknown").await.actor, None);
        assert_eq!(authenticate(&f, "").await.actor, None);
        assert_eq!(f.sessions.count(), 1);
        f.clock.advance(WEEK + Duration::from_secs(1));

        let output = authenticate(&f, &f.token).await;

        assert_eq!(output.actor, None);
        assert!(!output.session_touched);
        assert_eq!(f.sessions.count(), 0, "the expired row is deleted");
    }

    #[tokio::test]
    async fn authenticate_returns_none_for_an_orphan_session() {
        let f = fixture(WEEK).await;
        f.users.delete(f.user_id).await.unwrap();

        assert_eq!(authenticate(&f, &f.token).await.actor, None);
    }

    #[tokio::test]
    async fn authenticate_touches_after_threshold() {
        let cases = [
            (WEEK, 30, false),
            (WEEK, 90, true),
            (Duration::from_secs(10), 6, true),
        ];
        for (ttl, idle, touched) in cases {
            let f = fixture(ttl).await;
            f.clock.advance(Duration::from_secs(idle));

            let output = authenticate(&f, &f.token).await;

            assert!(output.actor.is_some(), "{ttl:?} after {idle}s");
            assert_eq!(output.session_touched, touched, "{ttl:?} after {idle}s");
            let stored = f.sessions.find_by_id(&f.token_hash).await.unwrap().unwrap();
            assert_eq!(stored.last_seen_at() == f.clock.now(), touched);
        }
    }

    #[tokio::test]
    async fn authenticate_slides_the_expiry_forward() {
        let ttl = Duration::from_secs(10);
        let f = fixture(ttl).await;
        f.clock.advance(Duration::from_secs(6));
        assert!(authenticate(&f, &f.token).await.actor.is_some());
        f.clock.advance(Duration::from_secs(6));

        assert!(authenticate(&f, &f.token).await.actor.is_some());
    }
}
