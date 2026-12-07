use axum::Router;
use axum::routing::{get, post, put};

use super::cancel_event_handler::cancel_event_handler;
use super::create_event_handler::create_event_handler;
use super::edit_event_handler::edit_event_handler;
use super::get_owned_event_handler::get_owned_event_handler;
use super::list_owned_events_handler::list_owned_events_handler;
use super::publish_event_handler::publish_event_handler;
use crate::http::router::HttpDeps;

/// The organizer's events under `/api/organizer/events`.
pub fn event_routes(deps: &HttpDeps) -> Router {
    Router::new()
        .route(
            "/api/organizer/events",
            get(list_owned_events_handler).with_state(deps.list_owned_events.clone()),
        )
        .route(
            "/api/organizer/events",
            post(create_event_handler).with_state(deps.create_event.clone()),
        )
        .route(
            "/api/organizer/events/{event_id}",
            get(get_owned_event_handler).with_state(deps.get_owned_event.clone()),
        )
        .route(
            "/api/organizer/events/{event_id}",
            put(edit_event_handler).with_state(deps.edit_event.clone()),
        )
        .route(
            "/api/organizer/events/{event_id}/publish",
            post(publish_event_handler).with_state(deps.publish_event.clone()),
        )
        .route(
            "/api/organizer/events/{event_id}/cancel",
            post(cancel_event_handler).with_state(deps.cancel_event.clone()),
        )
}
