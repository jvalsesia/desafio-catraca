//! The Unit of Work over a PostgreSQL transaction.

use std::any::Any;

use async_trait::async_trait;
use domain::shared::errors::AppError;
use domain::shared::unit_of_work::{Transaction, UnitOfWork};
use sqlx::{PgConnection, PgPool, Postgres};

use super::db_error::db_error;

pub struct PgUnitOfWork {
    pool: PgPool,
}

impl PgUnitOfWork {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// An open database transaction. Dropped without `commit`, it rolls back.
pub struct PgTransaction {
    inner: sqlx::Transaction<'static, Postgres>,
}

impl PgTransaction {
    /// The connection of a transaction handed to a Postgres repository.
    /// Another kind of transaction is a wiring mistake.
    pub(crate) fn connection(tx: &mut dyn Transaction) -> Result<&mut PgConnection, AppError> {
        tx.as_any_mut()
            .downcast_mut::<Self>()
            .map(|tx| &mut *tx.inner)
            .ok_or_else(|| AppError::internal("expected a PostgreSQL transaction"))
    }
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn begin(&self) -> Result<Box<dyn Transaction>, AppError> {
        let inner = self.pool.begin().await.map_err(db_error)?;
        Ok(Box::new(PgTransaction { inner }))
    }
}

#[async_trait]
impl Transaction for PgTransaction {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    async fn commit(self: Box<Self>) -> Result<(), AppError> {
        self.inner.commit().await.map_err(db_error)
    }
}
