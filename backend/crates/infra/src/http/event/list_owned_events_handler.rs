use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use domain::shared::pagination::{PageInput, PageOutput};
use serde::Deserialize;
use usecase::event::list_owned_events::{
    EventSummaryOutput, ListOwnedEventsInput, ListOwnedEventsUseCase,
};

use crate::http::error::HttpError;
use crate::http::extract::ApiQuery;
use crate::http::middleware::auth::CurrentUser;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageQuery {
    page: Option<i64>,
    page_size: Option<i64>,
}

/// `GET /api/organizer/events?page=&pageSize=` → `200` with the caller's events.
pub async fn list_owned_events_handler(
    State(list_owned_events): State<Arc<ListOwnedEventsUseCase>>,
    CurrentUser(actor): CurrentUser,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<PageOutput<EventSummaryOutput>>, HttpError> {
    let output = list_owned_events
        .execute(ListOwnedEventsInput {
            actor,
            page: PageInput::new(query.page, query.page_size),
        })
        .await?;
    Ok(Json(output))
}
