use std::sync::Arc;

use domain::shared::errors::AppError;
use domain::system::{DatabaseStatus, SystemQueries};
use serde::Serialize;

/// Body of a healthy `GET /health`: `{"status":"ok"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckHealthOutput {
    pub status: &'static str,
}

/// Reports whether the backend can serve requests: it is up and the database
/// answers.
pub struct CheckHealthUseCase {
    system_queries: Arc<dyn SystemQueries>,
}

impl CheckHealthUseCase {
    pub fn new(system_queries: Arc<dyn SystemQueries>) -> Self {
        Self { system_queries }
    }

    pub async fn execute(&self, _input: ()) -> Result<CheckHealthOutput, AppError> {
        match self.system_queries.database_status().await? {
            DatabaseStatus::Up => Ok(CheckHealthOutput { status: "ok" }),
            DatabaseStatus::Down => Err(AppError::unavailable("the database is not answering")),
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::shared::errors::ErrorKind;
    use infra::queries::system::in_memory_system_queries::InMemorySystemQueries;

    use super::*;

    #[tokio::test]
    async fn check_health_returns_ok_when_database_up() {
        let queries = Arc::new(InMemorySystemQueries::new(DatabaseStatus::Up));
        let use_case = CheckHealthUseCase::new(queries);

        let output = use_case.execute(()).await.unwrap();

        assert_eq!(output.status, "ok");
    }

    #[tokio::test]
    async fn check_health_fails_unavailable_when_database_down() {
        let queries = Arc::new(InMemorySystemQueries::new(DatabaseStatus::Down));
        let use_case = CheckHealthUseCase::new(queries);

        let err = use_case.execute(()).await.unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Unavailable);
        assert_eq!(err.code(), "unavailable");
    }
}
