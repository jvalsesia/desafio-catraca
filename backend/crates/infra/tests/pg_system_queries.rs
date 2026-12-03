//! `PgSystemQueries` against a real PostgreSQL (`DATABASE_URL`).

use domain::system::{DatabaseStatus, SystemQueries};
use infra::queries::system::pg_system_queries::PgSystemQueries;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn pg_system_queries_reports_up(pool: PgPool) {
    let queries = PgSystemQueries::new(pool);

    assert_eq!(queries.database_status().await.unwrap(), DatabaseStatus::Up);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_system_queries_reports_down_when_pool_is_closed(pool: PgPool) {
    pool.close().await;
    let queries = PgSystemQueries::new(pool);

    assert_eq!(
        queries.database_status().await.unwrap(),
        DatabaseStatus::Down
    );
}
