use axum::Router;
use axum::routing::{get, post};

use super::get_storefront_event_handler::get_storefront_event_handler;
use super::list_my_tickets_handler::list_my_tickets_handler;
use super::list_storefront_events_handler::list_storefront_events_handler;
use super::purchase_storefront_ticket_handler::purchase_storefront_ticket_handler;
use crate::http::router::HttpDeps;

/// The storefront channel under `/api/storefront`: two public reads, the
/// purchase and the participant's tickets.
pub fn storefront_routes(deps: &HttpDeps) -> Router {
    Router::new()
        .route(
            "/api/storefront/events",
            get(list_storefront_events_handler).with_state(deps.browse_storefront_events.clone()),
        )
        .route(
            "/api/storefront/events/{event_id}",
            get(get_storefront_event_handler).with_state(deps.get_storefront_event.clone()),
        )
        .route(
            "/api/storefront/events/{event_id}/tickets",
            post(purchase_storefront_ticket_handler).with_state(deps.purchase_ticket.clone()),
        )
        .route(
            "/api/storefront/tickets",
            get(list_my_tickets_handler).with_state(deps.get_my_tickets.clone()),
        )
}
