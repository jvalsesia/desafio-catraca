use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use usecase::storefront::get_my_tickets::{
    GetMyTicketsInput, GetMyTicketsUseCase, MyTicketsOutput,
};

use crate::http::error::HttpError;
use crate::http::middleware::auth::CurrentUser;

/// `GET /api/storefront/tickets` → `200 {"items":[…]}`, the caller's tickets.
pub async fn list_my_tickets_handler(
    State(get_my_tickets): State<Arc<GetMyTicketsUseCase>>,
    CurrentUser(actor): CurrentUser,
) -> Result<Json<MyTicketsOutput>, HttpError> {
    let output = get_my_tickets.execute(GetMyTicketsInput { actor }).await?;
    Ok(Json(output))
}
