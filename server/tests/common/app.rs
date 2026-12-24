//! The whole HTTP application, called in-process.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use rustgres::{AppState, config::Config, http::router, store::Store};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

pub const PASSWORD: &str = "open sesame";

#[derive(Clone)]
pub struct App {
    router: Router,
    cookie: Option<String>,
    _dir: Arc<tempfile::TempDir>,
}

pub struct Response {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers.get(name).map(|value| value.to_str().unwrap().to_owned())
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }

    pub fn lines(&self) -> super::Output {
        let lines = self.body.split(|b| *b == b'\n').filter(|line| !line.is_empty());
        super::Output(lines.map(|line| serde_json::from_slice(line).unwrap()).collect())
    }

    #[track_caller]
    pub fn ok(self) -> Self {
        assert!(
            self.status.is_success(),
            "{} {}",
            self.status,
            String::from_utf8_lossy(&self.body)
        );
        self
    }
}

impl App {
    pub fn new() -> App {
        App::with(|_| {})
    }

    pub fn with(change: impl FnOnce(&mut Config)) -> App {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config {
            password: PASSWORD.into(),
            key: None,
            data_dir: dir.path().into(),
            port: 8432,
            secure_cookie: false,
            database_url: None,
        };
        change(&mut config);
        let store = Store::open(&config.data_dir, config.key).unwrap();
        App { router: router(AppState::new(config, store)), cookie: None, _dir: Arc::new(dir) }
    }

    pub fn with_cookie(mut self, set_cookie: &str) -> App {
        self.cookie = Some(set_cookie.split(';').next().unwrap().to_owned());
        self
    }

    pub fn router(&self) -> Router {
        self.router.clone()
    }

    /// The cookie header of a logged-in app.
    pub fn cookie(&self) -> &str {
        self.cookie.as_deref().unwrap()
    }

    pub async fn login(self) -> App {
        let r = self.post("/api/login", json!({ "password": PASSWORD })).await.ok();
        self.with_cookie(&r.header("set-cookie").unwrap())
    }

    pub async fn start(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> axum::response::Response {
        let mut request =
            Request::builder().method(method).uri(path).header("host", "localhost:8432");
        if let Some(cookie) = &self.cookie {
            request = request.header("cookie", format!("other=1; {cookie}"));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = match body {
            Some(json) => {
                request = request.header("content-type", "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        self.router.clone().oneshot(request.body(body).unwrap()).await.unwrap()
    }

    pub async fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Response {
        let response = self.start(method, path, body, headers).await;
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes().to_vec();
        Response { status: parts.status, headers: parts.headers, body }
    }

    pub async fn get(&self, path: &str) -> Response {
        self.send("GET", path, None, &[]).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Response {
        self.send("POST", path, Some(body), &[]).await
    }

    pub async fn put(&self, path: &str, body: Value) -> Response {
        self.send("PUT", path, Some(body), &[]).await
    }

    pub async fn delete(&self, path: &str) -> Response {
        self.send("DELETE", path, None, &[]).await
    }
}
