use async_trait::async_trait;

use crate::shared::errors::AppError;

/// Read model: whether the database answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseStatus {
    Up,
    Down,
}

/// Read-side port for the health of the system's own dependencies.
#[async_trait]
pub trait SystemQueries: Send + Sync {
    async fn database_status(&self) -> Result<DatabaseStatus, AppError>;
}
