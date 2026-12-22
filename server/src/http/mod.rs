pub mod auth;
mod catalog;
mod connections;
mod files;
mod tabs;

use crate::{AppState, error::ApiError};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderValue, StatusCode, header},
    middleware::{Next, from_fn, from_fn_with_state},
    response::Response,
    routing::{get, post, put},
};

const BODY_LIMIT: usize = 16 * 1024 * 1024;
/// For requests from people who have not logged in.
const LOGIN_BODY_LIMIT: usize = 16 * 1024;

/// CodeMirror adds style elements, so inline styles must be allowed.
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
    form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

pub fn router(state: AppState) -> Router {
    let private = Router::new()
        .route("/me", get(|| async { StatusCode::OK }))
        .route("/logout", post(auth::logout))
        .route("/connections", get(connections::list).post(connections::create))
        .route("/connections/test", post(connections::test))
        .route("/connections/parse-url", post(connections::parse_url))
        .route("/connections/{id}", put(connections::update).delete(connections::delete))
        .route("/connections/{id}/catalog/schemas", get(catalog::schemas))
        .route("/connections/{id}/catalog/objects", get(catalog::objects))
        .route("/connections/{id}/catalog/search", get(catalog::search))
        .route("/connections/{id}/catalog/completion", get(catalog::completion))
        .route("/connections/{id}/catalog/details", get(catalog::details))
        .route("/tabs", get(tabs::list))
        .route("/tabs/{id}", put(tabs::save).delete(tabs::delete))
        .route("/tabs/{id}/run", post(tabs::run))
        .route("/split", post(tabs::split))
        .route("/tabs/{id}/explain", post(tabs::explain))
        .route("/tabs/{id}/table", post(tabs::table))
        .route("/tabs/{id}/edits/preview", post(tabs::preview_edits))
        .route("/tabs/{id}/edits/apply", post(tabs::apply_edits))
        .route("/tabs/{id}/connect", post(tabs::connect))
        .route("/tabs/{id}/cancel", post(tabs::cancel))
        .route("/tabs/{id}/disconnect", post(tabs::disconnect))
        .route("/tabs/{id}/results/{result}/rows", get(tabs::rows))
        .route("/tabs/{id}/results/{result}/count", get(tabs::count))
        .route("/tabs/{id}/results/{result}/cell", get(tabs::cell))
        .route("/tabs/{id}/results/{result}/export", get(tabs::export))
        .route("/tabs/{id}/exports/{key}", get(tabs::export_end))
        .route(
            "/export",
            post(tabs::export_rows).layer(DefaultBodyLimit::max(tabs::EXPORT_BODY_LIMIT)),
        )
        .route("/ping", post(tabs::ping))
        .route("/history", get(tabs::history).delete(tabs::clear_history))
        .route("/settings/{name}", get(tabs::setting).put(tabs::set_setting))
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "not_found", "Not found.") })
        .layer(from_fn_with_state(state.clone(), auth::require_login));
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/login", post(auth::login).layer(DefaultBodyLimit::max(LOGIN_BODY_LIMIT)))
        .nest("/api", private)
        .fallback(files::serve)
        .layer(from_fn(auth::require_same_origin))
        .layer(from_fn(headers))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(state)
}

async fn headers(request: Request, next: Next) -> Response {
    let api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CONTENT_POLICY));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    if api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
