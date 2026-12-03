use axum::Router;
use axum::routing::get;

use super::check_health_handler::check_health_handler;
use crate::http::router::HttpDeps;

pub fn system_routes(deps: &HttpDeps) -> Router {
    Router::new()
        .route("/health", get(check_health_handler))
        .with_state(deps.check_health.clone())
}
