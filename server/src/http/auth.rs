use crate::{AppState, config::Config, error::ApiError};
use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;

const COOKIE: &str = "rustgres_session";
const LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const FREE_FAILURES: u32 = 5;
const LONGEST_DELAY: u64 = 30;

/// The single user's password, and the browsers logged in with it.
pub struct Auth {
    password: [u8; 32],
    secure_cookie: bool,
    state: Mutex<Logins>,
}

#[derive(Default)]
struct Logins {
    /// Hashes of session tokens, with their expiry.
    sessions: HashMap<[u8; 32], Instant>,
    failures: u32,
    blocked_until: Option<Instant>,
}

impl Auth {
    pub fn new(config: &Config) -> Auth {
        Auth {
            password: hash(&config.password),
            secure_cookie: config.secure_cookie,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, Logins> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Checks the password and returns a new session token.
    fn login(&self, password: &str) -> Result<String, Response> {
        let mut state = self.state();
        let now = Instant::now();
        if let Some(wait) = state.blocked_until.and_then(|until| until.checked_duration_since(now))
        {
            let seconds = wait.as_secs_f64().ceil().max(1.0);
            let message = format!("Too many attempts. Try again in {seconds} s.");
            let error = ApiError::new(StatusCode::TOO_MANY_REQUESTS, "too_many_attempts", message);
            return Err(([(header::RETRY_AFTER, seconds.to_string())], error).into_response());
        }
        if !bool::from(hash(password).ct_eq(&self.password)) {
            state.failures = state.failures.saturating_add(1);
            if let Some(extra) = state.failures.checked_sub(FREE_FAILURES) {
                let delay = 1u64.checked_shl(extra).unwrap_or(LONGEST_DELAY).min(LONGEST_DELAY);
                state.blocked_until = Some(now + Duration::from_secs(delay));
            }
            let message = "That password is not right.";
            return Err(
                ApiError::new(StatusCode::UNAUTHORIZED, "wrong_password", message).into_response()
            );
        }
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|e| {
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())
                .into_response()
        })?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        state.failures = 0;
        state.blocked_until = None;
        state.sessions.retain(|_, expiry| *expiry > now);
        state.sessions.insert(hash(&token), now + LIFETIME);
        Ok(token)
    }

    fn is_logged_in(&self, headers: &HeaderMap) -> bool {
        let Some(token) = token(headers) else { return false };
        self.state().sessions.get(&hash(token)).is_some_and(|expiry| *expiry > Instant::now())
    }
}

fn hash(text: &str) -> [u8; 32] {
    Sha256::digest(text).into()
}

fn token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .find_map(|cookie| cookie.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

#[derive(Deserialize)]
pub struct Login {
    password: String,
}

pub async fn login(State(app): State<AppState>, Json(body): Json<Login>) -> Response {
    let token = match app.auth.login(&body.password) {
        Ok(token) => token,
        Err(response) => return response,
    };
    let secure = if app.auth.secure_cookie { "; Secure" } else { "" };
    let age = LIFETIME.as_secs();
    let cookie =
        format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={age}{secure}");
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
}

pub async fn logout(State(app): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = token(&headers) {
        app.auth.state().sessions.remove(&hash(token));
    }
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
}

pub async fn require_login(State(app): State<AppState>, request: Request, next: Next) -> Response {
    if app.auth.is_logged_in(request.headers()) {
        return next.run(request).await;
    }
    ApiError::new(StatusCode::UNAUTHORIZED, "login_required", "Log in first.").into_response()
}

/// Refuses API requests that another site made the browser send.
pub async fn require_same_origin(request: Request, next: Next) -> Response {
    if !request.uri().path().starts_with("/api/") || is_same_origin(request.headers()) {
        return next.run(request).await;
    }
    let message = "Requests from other sites are not allowed.";
    ApiError::new(StatusCode::FORBIDDEN, "cross_origin", message).into_response()
}

fn is_same_origin(headers: &HeaderMap) -> bool {
    // The browser's own judgement, which pages cannot change. Browsers send it over HTTPS and to
    // localhost. It also holds behind a proxy that changes the Host header.
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin" || site == "none";
    }
    let text = |name| headers.get(name).and_then(|value: &HeaderValue| value.to_str().ok());
    if !headers.contains_key(header::ORIGIN) {
        return true;
    }
    let origin = text(header::ORIGIN).and_then(|o| o.split_once("://")).map(|(_, host)| host);
    origin.is_some() && origin == text(header::HOST)
}
