use argon2::password_hash::{Error as PhcError, SaltString};
use argon2::password_hash::{PasswordHash as PhcString, PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use async_trait::async_trait;
use domain::account::{Password, PasswordHash, PasswordHasherGateway};
use domain::shared::errors::AppError;

/// OWASP parameters for argon2id: 19 MiB of memory, 2 passes, 1 lane.
const MEMORY_KIB: u32 = 19_456;
const PASSES: u32 = 2;
const LANES: u32 = 1;

const SALT_BYTES: usize = 16;

/// Hash of a throwaway password, with the parameters above: verifying against
/// it costs the same as verifying a real account's hash.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$PIKc61kVHtmaGGO405cZxg$llz0kwQP1fJ0Vj931mBEV3rpnhoMsbK6Rlq9nmIY1/8";

/// argon2id, stored as a PHC string. Hashing is CPU and memory bound, so it
/// runs on the blocking thread pool.
#[derive(Default)]
pub struct Argon2PasswordHasherGateway;

impl Argon2PasswordHasherGateway {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl PasswordHasherGateway for Argon2PasswordHasherGateway {
    async fn hash(&self, password: &Password) -> Result<PasswordHash, AppError> {
        let password = password.clone();
        blocking(move || hash_now(&password)).await
    }

    async fn verify(&self, password: &Password, hash: &PasswordHash) -> Result<bool, AppError> {
        let password = password.clone();
        let hash = hash.clone();
        blocking(move || verify_now(&password, hash.as_str())).await
    }

    async fn verify_dummy(&self, password: &Password) -> Result<(), AppError> {
        let password = password.clone();
        blocking(move || verify_now(&password, DUMMY_HASH).map(drop)).await
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(AppError::internal)?
}

fn argon2id() -> Result<Argon2<'static>, AppError> {
    let params = Params::new(MEMORY_KIB, PASSES, LANES, None).map_err(phc_error)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

fn hash_now(password: &Password) -> Result<PasswordHash, AppError> {
    let mut salt = [0_u8; SALT_BYTES];
    getrandom::fill(&mut salt).map_err(|err| AppError::internal(err.to_string()))?;
    let salt = SaltString::encode_b64(&salt).map_err(phc_error)?;
    let phc = argon2id()?
        .hash_password(password.expose().as_bytes(), &salt)
        .map_err(phc_error)?;
    Ok(PasswordHash::create(phc.to_string())?)
}

/// Verifies with the parameters recorded in the stored string.
fn verify_now(password: &Password, stored: &str) -> Result<bool, AppError> {
    let stored = PhcString::new(stored).map_err(phc_error)?;
    match argon2id()?.verify_password(password.expose().as_bytes(), &stored) {
        Ok(()) => Ok(true),
        Err(PhcError::Password) => Ok(false),
        Err(err) => Err(phc_error(err)),
    }
}

fn phc_error(err: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("password hashing failed: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_dummy_hash_is_well_formed_and_uses_the_same_parameters() {
        assert!(DUMMY_HASH.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        let gateway = Argon2PasswordHasherGateway::new();
        let password = Password::create("qualquer-senha").unwrap();

        gateway.verify_dummy(&password).await.unwrap();
    }
}
