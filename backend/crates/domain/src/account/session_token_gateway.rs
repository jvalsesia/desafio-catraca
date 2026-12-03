use super::session_token_vo::{SessionToken, SessionTokenHash};
use crate::shared::errors::AppError;

/// Issues session tokens and derives the hash under which they are stored.
pub trait SessionTokenGateway: Send + Sync {
    /// A new unguessable token, with its hash.
    fn issue(&self) -> Result<(SessionToken, SessionTokenHash), AppError>;
    fn hash(&self, token: &SessionToken) -> SessionTokenHash;
}
