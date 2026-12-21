use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use rustgres::{AppState, config::Config, http::router, store::Store};
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn healthz_needs_no_login() {
    let config = Config {
        password: "test".into(),
        key: None,
        data_dir: "unused".into(),
        port: 0,
        secure_cookie: false,
        database_url: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), None).unwrap();
    let app = router(AppState { config: Arc::new(config), store: Arc::new(store) });
    let response =
        app.oneshot(Request::get("/healthz").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.into_body().collect().await.unwrap().to_bytes(), "ok");
}
