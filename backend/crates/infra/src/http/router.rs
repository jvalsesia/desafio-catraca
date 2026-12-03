use std::sync::Arc;

use axum::Router;
use domain::shared::errors::AppError;
use usecase::system::check_health::CheckHealthUseCase;

use super::error::HttpError;
use super::system::system_routes::system_routes;

/// Everything the HTTP layer needs, built by the composition root.
/// One field per use case; no repository, pool or client ever appears here.
pub struct HttpDeps {
    pub check_health: Arc<CheckHealthUseCase>,
}

/// Merges every feature's routes. Later features add one `.merge(..)` line.
///
/// Anything that matches no route — in particular unknown `/api/*` paths —
/// gets the JSON envelope `404 {"error":"not_found"}`.
pub fn build_router(deps: &HttpDeps) -> Router {
    Router::new()
        .merge(system_routes(deps))
        .fallback(route_not_found)
}

async fn route_not_found() -> HttpError {
    AppError::not_found("no route matches this path").into()
}
