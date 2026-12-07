use std::collections::BTreeMap;

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use domain::shared::errors::{AppError, ErrorKind};
use serde::Serialize;

/// Central error mapper — the only place that knows about status codes.
///
/// Every error leaves the API as `{"error":"<snake_case_code>"}`; a validation
/// failure adds `"fields":{"<field>":"<code>"}`. Handlers return
/// `Result<_, HttpError>` and use `?`; they never pick a status.
#[derive(Debug)]
pub enum HttpError {
    /// The request did not have the expected shape (malformed JSON, missing
    /// field, wrong type). Raised by the extractors in `extract.rs`.
    InvalidRequest(String),
    App(AppError),
}

impl From<AppError> for HttpError {
    fn from(err: AppError) -> Self {
        Self::App(err)
    }
}

impl From<JsonRejection> for HttpError {
    fn from(rejection: JsonRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}

impl From<QueryRejection> for HttpError {
    fn from(rejection: QueryRejection) -> Self {
        Self::InvalidRequest(rejection.body_text())
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    fields: BTreeMap<&'static str, &'static str>,
    /// Numeric parameters (for example `occupiedSeats`), flattened next to
    /// `error`; absent when the error has none.
    #[serde(flatten)]
    params: BTreeMap<&'static str, i64>,
}

const fn status_of(kind: ErrorKind) -> StatusCode {
    match kind {
        ErrorKind::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::Conflict => StatusCode::CONFLICT,
        ErrorKind::Forbidden => StatusCode::FORBIDDEN,
        ErrorKind::Unauthorized => StatusCode::UNAUTHORIZED,
        ErrorKind::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            Self::InvalidRequest(detail) => {
                tracing::debug!(detail = %detail, "invalid request");
                let body = ErrorBody {
                    error: "invalid_request",
                    fields: BTreeMap::new(),
                    params: BTreeMap::new(),
                };
                (StatusCode::UNPROCESSABLE_ENTITY, body)
            }
            Self::App(err) => {
                match err.kind() {
                    // Log the cause; never leak it to the caller.
                    ErrorKind::Internal => tracing::error!(error = ?err, "internal error"),
                    ErrorKind::Unavailable => tracing::warn!(error = %err, "unavailable"),
                    _ => {}
                }
                let body = ErrorBody {
                    error: err.code(),
                    fields: err.fields().iter().copied().collect(),
                    params: err.params().iter().copied().collect(),
                };
                (status_of(err.kind()), body)
            }
        };
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    async fn render(err: HttpError) -> (StatusCode, String) {
        let response = err.into_response();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn http_error_maps_each_kind_to_status() {
        let cases = [
            (
                ErrorKind::Invalid,
                "invalid",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (ErrorKind::NotFound, "not_found", StatusCode::NOT_FOUND),
            (ErrorKind::Conflict, "conflict", StatusCode::CONFLICT),
            (ErrorKind::Forbidden, "forbidden", StatusCode::FORBIDDEN),
            (
                ErrorKind::Unauthorized,
                "unauthorized",
                StatusCode::UNAUTHORIZED,
            ),
            (
                ErrorKind::Unavailable,
                "unavailable",
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                ErrorKind::Internal,
                "internal_error",
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];
        for (kind, code, expected) in cases {
            let (status, body) = render(AppError::new(kind, code, "message").into()).await;
            assert_eq!(status, expected, "{kind:?}");
            assert_eq!(body, format!(r#"{{"error":"{code}"}}"#), "{kind:?}");
        }
    }

    #[tokio::test]
    async fn validation_error_maps_to_422_with_fields() {
        let err = AppError::validation(vec![
            ("password", "password_too_short"),
            ("email", "invalid_email"),
        ]);
        let (status, body) = render(err.into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body,
            r#"{"error":"validation_failed","fields":{"email":"invalid_email","password":"password_too_short"}}"#
        );
    }

    #[tokio::test]
    async fn params_are_flattened_next_to_the_error() {
        let err = AppError::validation(vec![("capacity", "capacity_below_occupied")])
            .with_param("occupiedSeats", 3);
        let (status, body) = render(err.into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body,
            r#"{"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":3}"#
        );
    }

    #[tokio::test]
    async fn access_errors_keep_the_plain_envelope() {
        let (status, body) = render(AppError::unauthorized().into()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, r#"{"error":"unauthorized"}"#);

        let (status, body) = render(AppError::forbidden().into()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body, r#"{"error":"forbidden"}"#);
    }

    #[tokio::test]
    async fn invalid_request_maps_to_422_invalid_request() {
        let (status, body) = render(HttpError::InvalidRequest("missing field".into())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body, r#"{"error":"invalid_request"}"#);
    }

    #[tokio::test]
    async fn internal_error_does_not_leak_the_cause() {
        let err = AppError::internal(std::io::Error::other("secret detail"));
        let (status, body) = render(err.into()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, r#"{"error":"internal_error"}"#);
    }
}
