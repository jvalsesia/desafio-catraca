//! Test fake of the Unit of Work.
//!
//! One transaction runs at a time, which stands in for the row locks of the
//! database. There is no rollback: use cases only write after every check has
//! passed.

use std::any::Any;
use std::sync::Arc;

use async_trait::async_trait;
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::{Transaction, UnitOfWork};
use tokio::sync::{Mutex, OwnedMutexGuard};

#[derive(Default)]
pub struct InMemoryUnitOfWork {
    lock: Arc<Mutex<()>>,
}

impl InMemoryUnitOfWork {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Holds the fake's only lock until it is committed or dropped.
pub struct InMemoryTransaction {
    _guard: OwnedMutexGuard<()>,
}

impl InMemoryTransaction {
    /// Checks that an in-memory repository got an in-memory transaction.
    pub(crate) fn check(tx: &mut dyn Transaction) -> Result<(), AppError> {
        tx.as_any_mut()
            .downcast_mut::<Self>()
            .map(|_| ())
            .ok_or_else(|| AppError::internal("expected an in-memory transaction"))
    }
}

#[async_trait]
impl UnitOfWork for InMemoryUnitOfWork {
    async fn begin(&self) -> Result<Box<dyn Transaction>, AppError> {
        let guard = self.lock.clone().lock_owned().await;
        Ok(Box::new(InMemoryTransaction { _guard: guard }))
    }
}

#[async_trait]
impl Transaction for InMemoryTransaction {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    async fn commit(self: Box<Self>) -> Result<(), AppError> {
        Ok(())
    }
}
