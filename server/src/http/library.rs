//! What Rustgres remembers for the user: history, statistics and saved queries.

use crate::{
    AppState,
    error::ApiError,
    store::{
        HistoryFilter, HistoryItem, HistoryStatus, NewSavedQuery, QueryStatistics, SavedQuery,
    },
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};

const MOST_SHOWN: u32 = 500;

type Result<T> = std::result::Result<T, ApiError>;

/// Answers a change to something that may no longer exist.
fn changed(found: bool, what: &str) -> Result<StatusCode> {
    found.then_some(StatusCode::NO_CONTENT).ok_or_else(|| ApiError::not_found(what))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wanted {
    connection_id: Option<String>,
    #[serde(default)]
    q: String,
    status: Option<HistoryStatus>,
    #[serde(default)]
    pinned: bool,
    before: Option<i64>,
    limit: Option<u32>,
}

pub async fn history(
    State(app): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Json<Vec<HistoryItem>>> {
    let usual = HistoryFilter::default();
    let filter = HistoryFilter {
        connection_id: wanted.connection_id,
        query: wanted.q,
        status: wanted.status,
        pinned: wanted.pinned,
        before: wanted.before,
        limit: wanted.limit.unwrap_or(usual.limit).min(MOST_SHOWN),
    };
    app.with_store(move |store| Ok(store.history(&filter)?)).await.map(Json)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clear {
    connection_id: Option<String>,
    /// Whether pinned entries go as well.
    #[serde(default)]
    pinned: bool,
}

pub async fn clear_history(
    State(app): State<AppState>,
    Query(clear): Query<Clear>,
) -> Result<Json<Value>> {
    let work = move |store: &crate::store::Store| {
        Ok(store.clear_history(clear.connection_id.as_deref(), clear.pinned)?)
    };
    Ok(Json(json!({ "deleted": app.with_store(work).await? })))
}

#[derive(Deserialize)]
pub struct Pin {
    pinned: bool,
}

pub async fn pin_history(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Json(pin): Json<Pin>,
) -> Result<StatusCode> {
    let found = app.with_store(move |store| Ok(store.pin_history(id, pin.pinned)?)).await?;
    changed(found, "The history entry")
}

pub async fn delete_history(
    State(app): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    let found = app.with_store(move |store| Ok(store.delete_history(id)?)).await?;
    changed(found, "The history entry")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Of {
    connection_id: String,
}

pub async fn statistics(
    State(app): State<AppState>,
    Query(of): Query<Of>,
) -> Result<Json<Vec<QueryStatistics>>> {
    app.with_store(move |store| Ok(store.statistics(&of.connection_id)?)).await.map(Json)
}

/// Sent in the body, so that the statement does not end up in the address.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfStatement {
    connection_id: String,
    sql: String,
}

pub async fn runs(
    State(app): State<AppState>,
    Json(of): Json<OfStatement>,
) -> Result<Json<Vec<HistoryItem>>> {
    app.with_store(move |store| Ok(store.runs(&of.connection_id, &of.sql)?)).await.map(Json)
}

pub async fn saved(State(app): State<AppState>) -> Result<Json<Vec<SavedQuery>>> {
    app.with_store(|store| Ok(store.saved_queries()?)).await.map(Json)
}

fn check(mut query: NewSavedQuery) -> Result<NewSavedQuery> {
    query.name = query.name.trim().to_owned();
    query.folder = query.folder.trim().to_owned();
    match query.name.is_empty() {
        true => Err(ApiError::invalid("Enter a name.")),
        false => Ok(query),
    }
}

pub async fn create_saved(
    State(app): State<AppState>,
    Json(query): Json<NewSavedQuery>,
) -> Result<Json<SavedQuery>> {
    let query = check(query)?;
    app.with_store(move |store| Ok(store.create_saved_query(&query)?)).await.map(Json)
}

pub async fn update_saved(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    Json(query): Json<NewSavedQuery>,
) -> Result<Json<SavedQuery>> {
    let query = check(query)?;
    let saved = app.with_store(move |store| Ok(store.update_saved_query(id, &query)?)).await?;
    saved.map(Json).ok_or_else(|| ApiError::not_found("The saved query"))
}

pub async fn delete_saved(State(app): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    let found = app.with_store(move |store| Ok(store.delete_saved_query(id)?)).await?;
    changed(found, "The saved query")
}
