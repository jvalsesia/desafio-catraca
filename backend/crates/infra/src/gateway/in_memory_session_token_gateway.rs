use std::sync::atomic::{AtomicU64, Ordering};

use domain::account::{SessionToken, SessionTokenGateway, SessionTokenHash};
use domain::shared::errors::AppError;

/// Test fake: `token-1`, `token-2`, … hashed as `hash:<token>`.
#[derive(Default)]
pub struct InMemorySessionTokenGateway {
    issued: AtomicU64,
}

impl InMemorySessionTokenGateway {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SessionTokenGateway for InMemorySessionTokenGateway {
    fn issue(&self) -> Result<(SessionToken, SessionTokenHash), AppError> {
        let number = self.issued.fetch_add(1, Ordering::SeqCst) + 1;
        let token = SessionToken::create(&format!("token-{number}"))?;
        let hash = self.hash(&token);
        Ok((token, hash))
    }

    fn hash(&self, token: &SessionToken) -> SessionTokenHash {
        SessionTokenHash::from_trusted(format!("hash:{}", token.expose()))
    }
}
