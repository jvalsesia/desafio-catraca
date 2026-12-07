//! `SqlSeedRunner` against a real PostgreSQL (`DATABASE_URL`, the `test-db`
//! service inside the gates container). `#[sqlx::test]` gives each test a
//! fresh database with the migrations applied.

use std::path::{Path, PathBuf};

use infra::persistence::seed_runner::{SeedError, SqlSeedRunner, sha256_hex};
use sqlx::PgPool;

const BOOTSTRAP_SEED: &str = "000_f01_bootstrap.sql";

fn seeds_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../seeds")
}

/// A scratch directory holding the given seed files; removed on drop.
struct TempSeeds(PathBuf);

impl TempSeeds {
    fn new(files: &[(&str, &str)]) -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("catraca-seeds-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        for (name, content) in files {
            std::fs::write(dir.join(name), content)?;
        }
        Ok(Self(dir))
    }
}

impl Drop for TempSeeds {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn count(pool: &PgPool, sql: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(sql).fetch_one(pool).await
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_runner_runs_files_in_lexical_order(pool: PgPool) {
    let seeds = TempSeeds::new(&[
        ("010_b.sql", "INSERT INTO scratch (label) VALUES ('b');"),
        (
            "001_a.sql",
            "CREATE TABLE IF NOT EXISTS scratch (id SERIAL PRIMARY KEY, label TEXT NOT NULL);\
             INSERT INTO scratch (label) VALUES ('a');",
        ),
        ("README.txt", "not a seed"),
    ])
    .unwrap();

    let report = SqlSeedRunner::new(pool.clone(), &seeds.0)
        .run()
        .await
        .unwrap();

    assert_eq!(report.files_run, vec!["001_a.sql", "010_b.sql"]);
    let labels: Vec<String> = sqlx::query_scalar("SELECT label FROM scratch ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(labels, vec!["a", "b"]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_runner_is_idempotent_on_second_run(pool: PgPool) {
    let runner = SqlSeedRunner::new(pool.clone(), seeds_dir());

    runner.run().await.unwrap();
    runner.run().await.unwrap();

    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM app_meta WHERE key = 'seed_version'"
        )
        .await
        .unwrap(),
        1
    );
    let value: String = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = 'seed_version'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(value, "1");
    let run_count: i32 = sqlx::query_scalar("SELECT run_count FROM seed_history WHERE name = $1")
        .bind(BOOTSTRAP_SEED)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(run_count, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_runner_rolls_back_failing_file_and_names_it(pool: PgPool) {
    let seeds = TempSeeds::new(&[
        (
            "001_ok.sql",
            "CREATE TABLE IF NOT EXISTS scratch (label TEXT NOT NULL);\
             INSERT INTO scratch (label) VALUES ('ok');",
        ),
        (
            "005_broken.sql",
            "INSERT INTO scratch (label) VALUES ('partial');\nSELEC this is not sql;",
        ),
    ])
    .unwrap();

    let err = SqlSeedRunner::new(pool.clone(), &seeds.0)
        .run()
        .await
        .unwrap_err();

    assert!(matches!(err, SeedError::Execute { .. }));
    assert!(err.to_string().contains("005_broken.sql"), "{err}");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM scratch WHERE label = 'partial'"
        )
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM seed_history WHERE name = '005_broken.sql'"
        )
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM seed_history WHERE name = '001_ok.sql'"
        )
        .await
        .unwrap(),
        1
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_runner_records_checksum(pool: PgPool) {
    let content = std::fs::read_to_string(seeds_dir().join(BOOTSTRAP_SEED)).unwrap();

    SqlSeedRunner::new(pool.clone(), seeds_dir())
        .run()
        .await
        .unwrap();

    let checksum: String = sqlx::query_scalar("SELECT checksum FROM seed_history WHERE name = $1")
        .bind(BOOTSTRAP_SEED)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(checksum, sha256_hex(&content));
}

#[sqlx::test(migrations = "../../migrations")]
async fn seed_runner_reports_a_missing_directory(pool: PgPool) {
    let err = SqlSeedRunner::new(pool, "/nonexistent/catraca-seeds")
        .run()
        .await
        .unwrap_err();

    assert!(matches!(err, SeedError::ReadDir { .. }));
}
