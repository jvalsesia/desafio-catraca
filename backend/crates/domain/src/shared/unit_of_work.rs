//! Transaction boundary owned by the use case.
//!
//! A write use case begins a transaction, hands it to every repository call
//! that must be atomic, and commits it. Dropping a transaction that was not
//! committed rolls it back. Each repository downcasts the transaction to the
//! type of its own adapter, so this module knows nothing about the storage.

use std::any::Any;

use async_trait::async_trait;

use super::errors::AppError;

#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn begin(&self) -> Result<Box<dyn Transaction>, AppError>;
}

#[async_trait]
pub trait Transaction: Send {
    /// For adapters to reach their concrete transaction type.
    fn as_any_mut(&mut self) -> &mut dyn Any;

    async fn commit(self: Box<Self>) -> Result<(), AppError>;
}
