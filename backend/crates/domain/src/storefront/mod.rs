//! The participant-facing reads: events on sale with their seats, and a
//! buyer's own storefront tickets. Read-only: nothing here changes state.

mod storefront_queries;

pub use storefront_queries::{StorefrontEventView, StorefrontQueries, StorefrontTicketView};
