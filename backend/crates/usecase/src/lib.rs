//! Application layer: one use case per file. Orchestration only — business
//! rules live in `domain`, I/O lives in `infra`.

pub mod account;
pub mod event;
pub mod storefront;
pub mod system;
pub mod ticket;
