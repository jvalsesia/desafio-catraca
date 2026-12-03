//! `PgUserRepository` and `PgSessionRepository` against a real PostgreSQL
//! (`DATABASE_URL`).

use std::time::Duration;

use chrono::{DateTime, SubsecRound, Utc};
use domain::account::{
    Email, PasswordHash, Role, Session, SessionRepository, SessionTokenHash, User, UserId,
    UserName, UserRepository,
};
use infra::repository::account::pg_session_repository::PgSessionRepository;
use infra::repository::account::pg_user_repository::PgUserRepository;
use sqlx::PgPool;

/// PostgreSQL keeps microseconds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

fn user(email: &str) -> User {
    User::create(
        UserName::from_trusted("Ana Souza".to_owned()),
        Email::from_trusted(email.to_owned()),
        PasswordHash::from_trusted("$argon2id$stub".to_owned()),
        now(),
    )
}

fn session(hash: &str, user_id: UserId, last_seen: DateTime<Utc>) -> Session {
    Session::create(
        SessionTokenHash::from_trusted(hash.to_owned()),
        user_id,
        last_seen,
    )
}

async fn session_count(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(pool)
        .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_user_repository_saves_and_finds(pool: PgPool) {
    let users = PgUserRepository::new(pool);
    let ana = user("ana@x.com");

    users.save(&ana).await.unwrap();

    let by_id = users.find_by_id(ana.id()).await.unwrap().unwrap();
    assert_eq!(by_id.name(), ana.name());
    assert_eq!(by_id.email(), ana.email());
    assert_eq!(by_id.role(), Role::Participant);
    assert_eq!(by_id.password_hash(), ana.password_hash());
    assert_eq!(by_id.created_at(), ana.created_at());
    let by_email = users.find_by_email(ana.email()).await.unwrap().unwrap();
    assert_eq!(by_email.id(), ana.id());
    assert!(
        users
            .find_by_id(UserId::generate())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_user_repository_save_is_an_upsert(pool: PgPool) {
    let users = PgUserRepository::new(pool);
    let ana = user("ana@x.com");
    users.save(&ana).await.unwrap();
    let renamed = User::restore(
        ana.id(),
        UserName::create("Ana Lima").unwrap(),
        ana.email().clone(),
        Role::Organizer,
        ana.password_hash().clone(),
        ana.created_at(),
    );

    users.save(&renamed).await.unwrap();

    let stored = users.find_by_id(ana.id()).await.unwrap().unwrap();
    assert_eq!(stored.name().as_str(), "Ana Lima");
    assert_eq!(stored.role(), Role::Organizer);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_user_repository_enforces_unique_email(pool: PgPool) {
    let users = PgUserRepository::new(pool);
    users.save(&user("ana@x.com")).await.unwrap();

    let err = users.save(&user("ana@x.com")).await.unwrap_err();

    assert_eq!(err.code(), "email_taken");
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_session_repository_saves_touches_and_deletes(pool: PgPool) {
    let users = PgUserRepository::new(pool.clone());
    let sessions = PgSessionRepository::new(pool);
    let ana = user("ana@x.com");
    users.save(&ana).await.unwrap();
    let opened_at = now();
    let mut opened = session("hash-1", ana.id(), opened_at);

    sessions.save(&opened).await.unwrap();
    opened.touch(opened_at + Duration::from_secs(90));
    sessions.save(&opened).await.unwrap();

    let stored = sessions
        .find_by_id(opened.token_hash())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored, opened);
    sessions.delete(opened.token_hash()).await.unwrap();
    sessions.delete(opened.token_hash()).await.unwrap();
    assert!(
        sessions
            .find_by_id(opened.token_hash())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_session_repository_delete_expired_keeps_recent_sessions(pool: PgPool) {
    let users = PgUserRepository::new(pool.clone());
    let sessions = PgSessionRepository::new(pool.clone());
    let ana = user("ana@x.com");
    users.save(&ana).await.unwrap();
    let cutoff = now();
    let minute = Duration::from_secs(60);
    for (hash, last_seen) in [
        ("old", cutoff - minute),
        ("edge", cutoff),
        ("recent", cutoff + minute),
    ] {
        sessions
            .save(&session(hash, ana.id(), last_seen))
            .await
            .unwrap();
    }

    sessions.delete_expired(cutoff).await.unwrap();

    let left: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, vec!["recent"]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_session_repository_cascades_on_user_delete(pool: PgPool) {
    let users = PgUserRepository::new(pool.clone());
    let sessions = PgSessionRepository::new(pool.clone());
    let ana = user("ana@x.com");
    users.save(&ana).await.unwrap();
    sessions
        .save(&session("hash-1", ana.id(), now()))
        .await
        .unwrap();
    assert_eq!(session_count(&pool).await.unwrap(), 1);

    users.delete(ana.id()).await.unwrap();

    assert_eq!(session_count(&pool).await.unwrap(), 0);
}
