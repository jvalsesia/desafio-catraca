use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use domain::account::{SessionToken, SessionTokenGateway, SessionTokenHash};
use domain::shared::errors::AppError;

use crate::persistence::seed_runner::sha256_hex;

const TOKEN_BYTES: usize = 32;

/// Opaque tokens from the operating system's random source, base64url encoded.
/// Their stored form is the SHA-256 hex of the encoded token, so a copy of the
/// database holds nothing a browser can present.
#[derive(Default)]
pub struct RandomSessionTokenGateway;

impl RandomSessionTokenGateway {
    pub fn new() -> Self {
        Self
    }
}

impl SessionTokenGateway for RandomSessionTokenGateway {
    fn issue(&self) -> Result<(SessionToken, SessionTokenHash), AppError> {
        let mut bytes = [0_u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|err| AppError::internal(err.to_string()))?;
        let token = SessionToken::create(&URL_SAFE_NO_PAD.encode(bytes))?;
        let hash = self.hash(&token);
        Ok((token, hash))
    }

    fn hash(&self, token: &SessionToken) -> SessionTokenHash {
        SessionTokenHash::from_trusted(sha256_hex(token.expose()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_distinct_url_safe_tokens_of_32_bytes() {
        let gateway = RandomSessionTokenGateway::new();

        let (first, first_hash) = gateway.issue().unwrap();
        let (second, _) = gateway.issue().unwrap();

        assert_ne!(first, second);
        assert_eq!(URL_SAFE_NO_PAD.decode(first.expose()).unwrap().len(), 32);
        assert_eq!(gateway.hash(&first), first_hash);
        assert_eq!(first_hash.as_str().len(), 64);
        assert_ne!(first_hash.as_str(), first.expose());
    }
}
