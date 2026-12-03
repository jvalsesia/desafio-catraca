//! The real argon2id gateway.

use domain::account::{Password, PasswordHasherGateway};
use infra::gateway::argon2_password_hasher_gateway::Argon2PasswordHasherGateway;

#[tokio::test]
async fn argon2_hash_is_phc_argon2id_and_verifies() {
    let hasher = Argon2PasswordHasherGateway::new();
    let password = Password::create("segredo123").unwrap();

    let hash = hasher.hash(&password).await.unwrap();

    assert!(
        hash.as_str().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{}",
        hash.as_str()
    );
    assert!(!hash.as_str().contains("segredo123"));
    assert!(hasher.verify(&password, &hash).await.unwrap());
    let wrong = Password::create("senha-errada").unwrap();
    assert!(!hasher.verify(&wrong, &hash).await.unwrap());
}

#[tokio::test]
async fn argon2_salts_every_hash() {
    let hasher = Argon2PasswordHasherGateway::new();
    let password = Password::create("segredo123").unwrap();

    let first = hasher.hash(&password).await.unwrap();
    let second = hasher.hash(&password).await.unwrap();

    assert_ne!(first.as_str(), second.as_str());
}
