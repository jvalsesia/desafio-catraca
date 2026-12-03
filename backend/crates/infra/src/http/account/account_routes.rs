use axum::Router;
use axum::routing::{get, post};

use super::check_access_account_handler::check_access_account_handler;
use super::get_current_account_handler::get_current_account_handler;
use super::log_in_account_handler::log_in_account_handler;
use super::log_out_account_handler::log_out_account_handler;
use super::sign_up_account_handler::sign_up_account_handler;
use crate::http::router::HttpDeps;

/// Accounts and sessions under `/api/auth`. Sign-up is the only route that
/// creates an account, and it only creates participants.
pub fn account_routes(deps: &HttpDeps) -> Router {
    Router::new()
        .route(
            "/api/auth/signup",
            post(sign_up_account_handler).with_state(deps.sign_up_account.clone()),
        )
        .route(
            "/api/auth/login",
            post(log_in_account_handler).with_state(deps.log_in_account.clone()),
        )
        .route(
            "/api/auth/logout",
            post(log_out_account_handler).with_state(deps.log_out_account.clone()),
        )
        .route(
            "/api/auth/me",
            get(get_current_account_handler).with_state(deps.get_current_account.clone()),
        )
        // Asked by the web server before it serves a guarded page.
        .route(
            "/api/auth/access/{area}",
            get(check_access_account_handler).with_state(deps.check_access_account.clone()),
        )
}
