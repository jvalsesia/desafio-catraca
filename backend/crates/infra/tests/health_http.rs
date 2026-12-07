//! The HTTP router driven in memory with `tower::ServiceExt::oneshot`, over
//! the in-memory fakes.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use axum::routing::post;
use domain::system::DatabaseStatus;
use infra::http::error::HttpError;
use infra::http::extract::ApiJson;
use infra::http::router::{HttpDeps, build_router};
use infra::queries::system::in_memory_system_queries::InMemorySystemQueries;
use tower::ServiceExt;
use usecase::system::check_health::CheckHealthUseCase;

fn router(status: DatabaseStatus) -> Router {
    let queries = Arc::new(InMemorySystemQueries::new(status));
    let deps = HttpDeps {
        check_health: Arc::new(CheckHealthUseCase::new(queries)),
    };
    build_router(&deps)
}

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

async fn send(
    router: Router,
    request: Request<Body>,
) -> TestResult<(StatusCode, Option<String>, String)> {
    let response = router.oneshot(request).await?;
    let status = response.status();
    let content_type = match response.headers().get(header::CONTENT_TYPE) {
        Some(value) => Some(value.to_str()?.to_owned()),
        None => None,
    };
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    Ok((status, content_type, String::from_utf8(bytes.to_vec())?))
}

fn get(uri: &str) -> Request<Body> {
    let mut request = Request::new(Body::empty());
    *request.uri_mut() = uri.parse().unwrap_or_default();
    request
}

#[tokio::test]
async fn get_health_returns_200_ok_json() {
    let (status, content_type, body) = send(router(DatabaseStatus::Up), get("/health"))
        .await
        .unwrap();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("application/json"));
    assert_eq!(body, r#"{"status":"ok"}"#);
}

#[tokio::test]
async fn get_health_returns_503_when_database_down() {
    let (status, content_type, body) = send(router(DatabaseStatus::Down), get("/health"))
        .await
        .unwrap();

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(content_type.as_deref(), Some("application/json"));
    assert_eq!(body, r#"{"error":"unavailable"}"#);
}

#[tokio::test]
async fn unknown_api_route_returns_json_404() {
    for uri in ["/api/nope", "/api/rota-inexistente", "/api/partner/x/y"] {
        let (status, content_type, body) =
            send(router(DatabaseStatus::Up), get(uri)).await.unwrap();

        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(content_type.as_deref(), Some("application/json"), "{uri}");
        assert_eq!(body, r#"{"error":"not_found"}"#, "{uri}");
    }
}

#[tokio::test]
async fn api_json_rejection_returns_422_invalid_request() {
    async fn echo(ApiJson(body): ApiJson<serde_json::Value>) -> Result<String, HttpError> {
        Ok(body.to_string())
    }
    let app: Router = Router::new().route("/echo", post(echo));
    let request = Request::post("/echo")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();

    let (status, _, body) = send(app, request).await.unwrap();

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body, r#"{"error":"invalid_request"}"#);
}
