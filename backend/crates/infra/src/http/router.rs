use std::sync::Arc;

use axum::Router;
use domain::shared::errors::AppError;
use usecase::account::authenticate_account::AuthenticateAccountUseCase;
use usecase::account::check_access_account::CheckAccessAccountUseCase;
use usecase::account::get_current_account::GetCurrentAccountUseCase;
use usecase::account::log_in_account::LogInAccountUseCase;
use usecase::account::log_out_account::LogOutAccountUseCase;
use usecase::account::sign_up_account::SignUpAccountUseCase;
use usecase::system::check_health::CheckHealthUseCase;

use super::account::account_routes::account_routes;
use super::error::HttpError;
use super::system::system_routes::system_routes;

/// Everything the HTTP layer needs, built by the composition root.
/// One field per use case; no repository, pool or client ever appears here.
pub struct HttpDeps {
    pub check_health: Arc<CheckHealthUseCase>,
    pub sign_up_account: Arc<SignUpAccountUseCase>,
    pub log_in_account: Arc<LogInAccountUseCase>,
    pub log_out_account: Arc<LogOutAccountUseCase>,
    /// Drives the `authenticate` layer, installed over the whole router.
    pub authenticate_account: Arc<AuthenticateAccountUseCase>,
    pub get_current_account: Arc<GetCurrentAccountUseCase>,
    pub check_access_account: Arc<CheckAccessAccountUseCase>,
}

/// Merges every feature's routes. Later features add one `.merge(..)` line.
///
/// Anything that matches no route — in particular unknown `/api/*` paths —
/// gets the JSON envelope `404 {"error":"not_found"}`.
pub fn build_router(deps: &HttpDeps) -> Router {
    Router::new()
        .merge(system_routes(deps))
        .merge(account_routes(deps))
        .fallback(route_not_found)
}

async fn route_not_found() -> HttpError {
    AppError::not_found("no route matches this path").into()
}
