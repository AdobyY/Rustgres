mod common;

use axum::http::StatusCode;
use common::app::{App, PASSWORD};
use serde_json::json;

#[tokio::test]
async fn api_requires_login() {
    let app = App::new();
    for path in ["/api/me", "/api/anything"] {
        let r = app.get(path).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(r.json()["error"]["code"], "login_required");
    }
    let r = app.post("/api/login", json!({ "password": "wrong" })).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.json()["error"]["code"], "wrong_password");
    assert!(r.header("set-cookie").is_none());
}

#[tokio::test]
async fn login_sets_a_strict_cookie() {
    for secure in [false, true] {
        let app = App::with(|config| config.secure_cookie = secure);
        let r = app.post("/api/login", json!({ "password": PASSWORD })).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        let cookie = r.header("set-cookie").unwrap();
        for part in ["rustgres_session=", "HttpOnly", "SameSite=Strict", "Path=/"] {
            assert!(cookie.contains(part), "{cookie}");
        }
        assert_eq!(cookie.contains("Secure"), secure);
        let app = app.with_cookie(&cookie);
        assert_eq!(app.get("/api/me").await.status, StatusCode::OK);
        assert_eq!(app.get("/api/anything").await.status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn logout_invalidates_cookie() {
    let app = App::new().login().await;
    assert_eq!(app.post("/api/logout", json!({})).await.status, StatusCode::NO_CONTENT);
    assert_eq!(app.get("/api/me").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn cross_origin_changes_are_refused() {
    let app = App::new().login().await;
    let logout = |headers: &'static [(&str, &str)]| {
        app.send("POST", "/api/logout", Some(json!({})), headers)
    };
    for headers in [
        &[("origin", "http://evil.test")][..],
        &[("origin", "null")],
        &[("sec-fetch-site", "cross-site")],
        &[("sec-fetch-site", "same-site")],
        &[("origin", "http://localhost:9999")],
    ] {
        assert_eq!(logout(headers).await.status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let evil = app.send("GET", "/api/me", None, &[("sec-fetch-site", "cross-site")]).await;
    assert_eq!(evil.status, StatusCode::FORBIDDEN);
    assert_eq!(logout(&[("origin", "http://localhost:8432")]).await.status, StatusCode::NO_CONTENT);
    // The session has ended, so the checks after this one refuse the request.
    // A proxy may change the Host header. The browser's own judgement does not depend on it.
    const PROXIED: &[(&str, &str)] =
        &[("origin", "https://db.example.com"), ("sec-fetch-site", "same-origin")];
    assert_eq!(logout(PROXIED).await.status, StatusCode::UNAUTHORIZED);
    const EVIL: &[(&str, &str)] =
        &[("origin", "http://localhost:8432"), ("sec-fetch-site", "cross-site")];
    assert_eq!(logout(EVIL).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn failures_slow_down_logins() {
    let app = App::new();
    let login = |password: &'static str| app.post("/api/login", json!({ "password": password }));
    for _ in 0..5 {
        assert_eq!(login("wrong").await.status, StatusCode::UNAUTHORIZED);
    }
    let r = login(PASSWORD).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.header("retry-after").as_deref(), Some("1"));
    tokio::time::sleep(std::time::Duration::from_millis(1050)).await;
    assert_eq!(login(PASSWORD).await.status, StatusCode::NO_CONTENT);
    assert_eq!(login("wrong").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn security_headers_are_always_set() {
    let app = App::new();
    for path in ["/healthz", "/api/me", "/"] {
        let r = app.get(path).await;
        let policy = r.header("content-security-policy").unwrap();
        assert!(policy.contains("default-src 'none'"), "{policy}");
        assert!(policy.contains("frame-ancestors 'none'"));
        assert!(!policy.contains("script-src 'self' 'unsafe"));
        assert!(policy.contains("font-src 'self'; manifest-src 'self'"));
        assert_eq!(r.header("x-content-type-options").as_deref(), Some("nosniff"));
        assert_eq!(r.header("referrer-policy").as_deref(), Some("no-referrer"));
    }
    assert_eq!(app.get("/api/me").await.header("cache-control").as_deref(), Some("no-store"));
}

#[tokio::test]
async fn strangers_cannot_send_large_bodies() {
    let app = App::new();
    let r = app.post("/api/login", json!({ "password": "x".repeat(100_000) })).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
}
