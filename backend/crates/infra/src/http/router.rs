use std::sync::Arc;

use axum::Router;
use domain::shared::errors::AppError;
use usecase::account::authenticate_account::AuthenticateAccountUseCase;
use usecase::account::check_access_account::CheckAccessAccountUseCase;
use usecase::account::get_current_account::GetCurrentAccountUseCase;
use usecase::account::log_in_account::LogInAccountUseCase;
use usecase::account::log_out_account::LogOutAccountUseCase;
use usecase::account::sign_up_account::SignUpAccountUseCase;
use usecase::event::cancel_event::CancelEventUseCase;
use usecase::event::create_event::CreateEventUseCase;
use usecase::event::edit_event::EditEventUseCase;
use usecase::event::get_owned_event::GetOwnedEventUseCase;
use usecase::event::list_owned_events::ListOwnedEventsUseCase;
use usecase::event::publish_event::PublishEventUseCase;
use usecase::storefront::browse_storefront_events::BrowseStorefrontEventsUseCase;
use usecase::storefront::get_my_tickets::GetMyTicketsUseCase;
use usecase::storefront::get_storefront_event::GetStorefrontEventUseCase;
use usecase::system::check_health::CheckHealthUseCase;
use usecase::ticket::purchase_ticket::PurchaseTicketUseCase;

use super::account::account_routes::account_routes;
use super::error::HttpError;
use super::event::event_routes::event_routes;
use super::storefront::storefront_routes::storefront_routes;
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
    pub create_event: Arc<CreateEventUseCase>,
    pub edit_event: Arc<EditEventUseCase>,
    pub publish_event: Arc<PublishEventUseCase>,
    pub cancel_event: Arc<CancelEventUseCase>,
    pub get_owned_event: Arc<GetOwnedEventUseCase>,
    pub list_owned_events: Arc<ListOwnedEventsUseCase>,
    /// The one purchase operation: the storefront and the partner API each add
    /// their route and call it.
    pub purchase_ticket: Arc<PurchaseTicketUseCase>,
    pub browse_storefront_events: Arc<BrowseStorefrontEventsUseCase>,
    pub get_storefront_event: Arc<GetStorefrontEventUseCase>,
    pub get_my_tickets: Arc<GetMyTicketsUseCase>,
}

/// Merges every feature's routes. Later features add one `.merge(..)` line.
///
/// Anything that matches no route — in particular unknown `/api/*` paths —
/// gets the JSON envelope `404 {"error":"not_found"}`.
pub fn build_router(deps: &HttpDeps) -> Router {
    Router::new()
        .merge(system_routes(deps))
        .merge(account_routes(deps))
        .merge(event_routes(deps))
        .merge(storefront_routes(deps))
        .fallback(route_not_found)
}

async fn route_not_found() -> HttpError {
    AppError::not_found("no route matches this path").into()
}
