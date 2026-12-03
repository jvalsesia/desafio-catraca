use std::sync::Arc;

use domain::account::{SessionRepository, SessionToken, SessionTokenGateway};
use domain::shared::errors::AppError;

pub struct LogOutAccountInput {
    /// The cookie value, when the request carried one.
    pub session_token: Option<String>,
}

/// Invalidates a session on the server. Logging out without a session, or with
/// one that no longer exists, succeeds.
pub struct LogOutAccountUseCase {
    session_repo: Arc<dyn SessionRepository>,
    token_gateway: Arc<dyn SessionTokenGateway>,
}

impl LogOutAccountUseCase {
    pub fn new(
        session_repo: Arc<dyn SessionRepository>,
        token_gateway: Arc<dyn SessionTokenGateway>,
    ) -> Self {
        Self {
            session_repo,
            token_gateway,
        }
    }

    pub async fn execute(&self, input: LogOutAccountInput) -> Result<(), AppError> {
        let token = input
            .session_token
            .and_then(|raw| SessionToken::create(&raw).ok());
        if let Some(token) = token {
            self.session_repo
                .delete(&self.token_gateway.hash(&token))
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use domain::account::{Session, UserId};
    use infra::gateway::in_memory_session_token_gateway::InMemorySessionTokenGateway;
    use infra::repository::account::in_memory_session_repository::InMemorySessionRepository;

    use super::*;

    fn input(token: Option<&str>) -> LogOutAccountInput {
        LogOutAccountInput {
            session_token: token.map(str::to_owned),
        }
    }

    #[tokio::test]
    async fn log_out_deletes_session_and_is_idempotent() {
        let sessions = Arc::new(InMemorySessionRepository::new());
        let tokens = Arc::new(InMemorySessionTokenGateway::new());
        let (token, hash) = tokens.issue().unwrap();
        let (_, other_hash) = tokens.issue().unwrap();
        for hash in [hash.clone(), other_hash] {
            let session = Session::create(hash, UserId::generate(), Default::default());
            sessions.save(&session).await.unwrap();
        }
        let use_case = LogOutAccountUseCase::new(sessions.clone(), tokens);

        use_case.execute(input(Some(token.expose()))).await.unwrap();
        use_case.execute(input(Some(token.expose()))).await.unwrap();

        assert!(sessions.find_by_id(&hash).await.unwrap().is_none());
        assert_eq!(sessions.count(), 1);
    }

    #[tokio::test]
    async fn log_out_without_a_session_succeeds() {
        let use_case = LogOutAccountUseCase::new(
            Arc::new(InMemorySessionRepository::new()),
            Arc::new(InMemorySessionTokenGateway::new()),
        );

        use_case.execute(input(None)).await.unwrap();
        use_case.execute(input(Some(""))).await.unwrap();
    }
}
