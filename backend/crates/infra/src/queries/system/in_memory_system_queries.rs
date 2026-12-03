use std::sync::RwLock;

use async_trait::async_trait;
use domain::shared::errors::AppError;
use domain::system::{DatabaseStatus, SystemQueries};

/// Test fake with a settable database status.
pub struct InMemorySystemQueries {
    status: RwLock<DatabaseStatus>,
}

impl InMemorySystemQueries {
    pub fn new(status: DatabaseStatus) -> Self {
        Self {
            status: RwLock::new(status),
        }
    }

    pub fn change_status(&self, status: DatabaseStatus) {
        match self.status.write() {
            Ok(mut guard) => *guard = status,
            Err(poisoned) => *poisoned.into_inner() = status,
        }
    }
}

#[async_trait]
impl SystemQueries for InMemorySystemQueries {
    async fn database_status(&self) -> Result<DatabaseStatus, AppError> {
        let status = match self.status.read() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        };
        Ok(status)
    }
}
