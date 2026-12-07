use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use usecase::ticket::purchase_ticket::{
    PurchaseBuyer, PurchaseTicketInput, PurchaseTicketOutput, PurchaseTicketUseCase,
};

use crate::http::error::HttpError;
use crate::http::extract::ApiJson;
use crate::http::middleware::auth::CurrentUser;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseBody {
    card_number: String,
}

/// `POST /api/storefront/events/{event_id}/tickets` → `201` with the pending
/// ticket. The session is checked before the body is read, so a request
/// without one creates nothing. F04's use case does the rest.
pub async fn purchase_storefront_ticket_handler(
    State(purchase_ticket): State<Arc<PurchaseTicketUseCase>>,
    CurrentUser(actor): CurrentUser,
    Path(event_id): Path<String>,
    ApiJson(body): ApiJson<PurchaseBody>,
) -> Result<(StatusCode, Json<PurchaseTicketOutput>), HttpError> {
    let output = purchase_ticket
        .execute(PurchaseTicketInput {
            event_id,
            card_number: body.card_number,
            buyer: PurchaseBuyer::Storefront(actor),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(output)))
}
