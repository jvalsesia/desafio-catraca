//! `020_f02_accounts.sql` run by the real seed runner against a real
//! PostgreSQL (`DATABASE_URL`).

use std::path::{Path, PathBuf};

use domain::account::{
    Email, Password, PasswordHasherGateway, Role, User, UserName, UserRepository,
};
use infra::gateway::argon2_password_hasher_gateway::Argon2PasswordHasherGateway;
use infra::persistence::seed_runner::SqlSeedRunner;
use infra::repository::account::pg_user_repository::PgUserRepository;
use sqlx::PgPool;

/// `(id, name, e-mail, role)` as documented in the README and the spec.
const SEEDED: [(&str, &str, &str, &str); 3] = [
    (
        "0f020000-0000-4000-8000-00000000000a",
        "Organizador A",
        "organizador.a@catraca.dev",
        "organizer",
    ),
    (
        "0f020000-0000-4000-8000-00000000000b",
        "Organizador B",
        "organizador.b@catraca.dev",
        "organizer",
    ),
    (
        "0f020000-0000-4000-8000-00000000000c",
        "Participante",
        "participante@catraca.dev",
        "participant",
    ),
];

fn seeds_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seeds")
}

async fn accounts(pool: &PgPool) -> sqlx::Result<Vec<(String, String, String, String)>> {
    sqlx::query_as("SELECT id::text, name, email, role FROM users ORDER BY id")
        .fetch_all(pool)
        .await
}

fn expected() -> Vec<(String, String, String, String)> {
    SEEDED
        .iter()
        .map(|(id, name, email, role)| {
            (
                (*id).to_owned(),
                (*name).to_owned(),
                (*email).to_owned(),
                (*role).to_owned(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_accounts_twice_keeps_three_rows(pool: PgPool) {
    let runner = SqlSeedRunner::new(pool.clone(), seeds_dir());

    runner.run().await.unwrap();
    assert_eq!(accounts(&pool).await.unwrap(), expected());
    runner.run().await.unwrap();

    assert_eq!(accounts(&pool).await.unwrap(), expected());
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_rerun_restores_the_documented_values(pool: PgPool) {
    let runner = SqlSeedRunner::new(pool.clone(), seeds_dir());
    runner.run().await.unwrap();
    sqlx::query("UPDATE users SET name = 'Outro Nome', role = 'participant', password_hash = 'x'")
        .execute(&pool)
        .await
        .unwrap();

    runner.run().await.unwrap();

    assert_eq!(accounts(&pool).await.unwrap(), expected());
    let broken: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE password_hash = 'x'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(broken, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn seeded_passwords_verify_catraca123(pool: PgPool) {
    SqlSeedRunner::new(pool.clone(), seeds_dir())
        .run()
        .await
        .unwrap();
    let users = PgUserRepository::new(pool);
    let hasher = Argon2PasswordHasherGateway::new();
    let password = Password::create("catraca123").unwrap();
    let mut hashes = Vec::new();

    for (_, name, email, role) in SEEDED {
        // The seed bypasses the domain, so it must satisfy it on its own.
        let email = Email::create(email).unwrap();
        let user: User = users.find_by_email(&email).await.unwrap().unwrap();
        assert_eq!(user.name(), &UserName::create(name).unwrap());
        assert_eq!(user.role(), Role::create(role).unwrap());
        let hash = user.password_hash();
        assert!(hash.as_str().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(hasher.verify(&password, hash).await.unwrap(), "{name}");
        hashes.push(hash.as_str().to_owned());
    }

    hashes.sort();
    hashes.dedup();
    assert_eq!(hashes.len(), 3, "each account has its own salt");
}
