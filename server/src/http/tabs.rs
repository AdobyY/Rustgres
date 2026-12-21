use super::connections::resolve;
use crate::{
    AppState,
    error::ApiError,
    pg::{
        event::{Event, Tx},
        session::Session,
    },
    store::{EditorTab, HistoryItem, SaveTab, Store},
};
use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{convert::Infallible, sync::Arc};
use tokio::sync::mpsc;

const HISTORY_SHOWN: u32 = 200;
/// Events waiting for a slow browser.
const QUEUE: usize = 64;

type Result<T> = std::result::Result<T, ApiError>;

#[derive(Serialize)]
pub struct TabInfo {
    #[serde(flatten)]
    tab: EditorTab,
    /// The transaction state of the tab's session, when it has one.
    tx: Tx,
}

pub async fn list(State(app): State<AppState>) -> Result<Json<Vec<TabInfo>>> {
    let tabs = app.with_store(|store| Ok(store.list_tabs()?)).await?;
    let info = |tab: EditorTab| TabInfo {
        tx: app.sessions.get(&tab.id).map_or(Tx::Auto, |session| session.tx()),
        tab,
    };
    Ok(Json(tabs.into_iter().map(info).collect()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabForm {
    connection_id: String,
    title: String,
    sql: String,
    position: i64,
    revision: i64,
}

pub async fn save(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(form): Json<TabForm>,
) -> Result<Response> {
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if id.len() > 64 || !id.chars().all(valid) {
        return Err(ApiError::invalid("The tab id is not valid."));
    }
    let tab = EditorTab {
        id,
        connection_id: form.connection_id,
        title: form.title,
        sql: form.sql,
        position: form.position,
        revision: form.revision,
    };
    Ok(match app.with_store(move |store| Ok(store.save_tab(&tab)?)).await? {
        SaveTab::Saved { revision } => Json(json!({ "revision": revision })).into_response(),
        SaveTab::Conflict { current } => {
            let message = "This tab was changed in another window.";
            let error = json!({ "code": "conflict", "message": message });
            let body = json!({ "error": error, "current": current });
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
    })
}

pub async fn delete(State(app): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    app.sessions.close(&id).await;
    app.with_store(move |store| Ok(store.delete_tab(&id)?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    connection_id: String,
    script: String,
}

pub async fn run(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Run>,
) -> Result<Response> {
    let config = resolve(&app, &body.connection_id).await?;
    let session = app.sessions.get_or_open(&id, &config).await?;
    let (sender, receiver) = mpsc::channel(QUEUE);
    tokio::spawn(async move { session.run(&body.script, sender).await });
    let history =
        Recorder { store: app.store.clone(), connection_id: body.connection_id, running: None };
    Ok(stream(receiver, Some(history)))
}

/// Opens the tab's session without running anything.
pub async fn connect(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Connect>,
) -> Result<StatusCode> {
    let config = resolve(&app, &body.connection_id).await?;
    app.sessions.get_or_open(&id, &config).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connect {
    connection_id: String,
}

#[derive(Deserialize)]
pub struct Script {
    script: String,
}

/// Finds the statements in a script, so the editor needs no splitter of its own.
pub async fn split(Json(body): Json<Script>) -> Json<Value> {
    let range = |s: crate::sql::Statement| json!({ "start": s.start, "end": s.end });
    Json(crate::sql::split(&body.script).into_iter().map(range).collect())
}

fn session(app: &AppState, tab: &str) -> Result<Arc<Session>> {
    app.sessions.get(tab).ok_or_else(|| ApiError::not_found("The tab's session"))
}

#[derive(Deserialize)]
pub struct Offset {
    offset: u64,
}

pub async fn rows(
    State(app): State<AppState>,
    Path((id, result)): Path<(String, u64)>,
    Query(query): Query<Offset>,
) -> Result<Response> {
    let session = session(&app, &id)?;
    let (sender, receiver) = mpsc::channel(QUEUE);
    tokio::spawn(async move { session.rows(result, query.offset, sender).await });
    Ok(stream(receiver, None))
}

pub async fn count(
    State(app): State<AppState>,
    Path((id, result)): Path<(String, u64)>,
) -> Result<Json<Value>> {
    let count = session(&app, &id)?.count(result).await?;
    Ok(Json(json!({ "count": count })))
}

#[derive(Deserialize)]
pub struct CellAt {
    row: u64,
    column: usize,
}

pub async fn cell(
    State(app): State<AppState>,
    Path((id, result)): Path<(String, u64)>,
    Query(at): Query<CellAt>,
) -> Result<Json<Value>> {
    let value = session(&app, &id)?.cell(result, at.row, at.column).await?;
    Ok(Json(json!({ "value": value })))
}

pub async fn cancel(State(app): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    if let Some(session) = app.sessions.get(&id) {
        session.cancel().await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn disconnect(State(app): State<AppState>, Path(id): Path<String>) -> StatusCode {
    app.sessions.close(&id).await;
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ping {
    tab_ids: Vec<String>,
}

pub async fn ping(State(app): State<AppState>, Json(body): Json<Ping>) -> StatusCode {
    app.sessions.ping(&body.tab_ids);
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    connection_id: String,
    #[serde(default)]
    q: String,
}

pub async fn history(
    State(app): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Vec<HistoryItem>>> {
    let find =
        move |store: &Store| Ok(store.history(&query.connection_id, &query.q, HISTORY_SHOWN)?);
    app.with_store(find).await.map(Json)
}

pub async fn clear_history(
    State(app): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> Result<StatusCode> {
    app.with_store(move |store| Ok(store.clear_history(&query.connection_id)?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn check_setting(name: &str) -> Result<()> {
    match name {
        "theme" | "layout" => Ok(()),
        _ => Err(ApiError::not_found("The setting")),
    }
}

pub async fn setting(State(app): State<AppState>, Path(name): Path<String>) -> Result<Json<Value>> {
    check_setting(&name)?;
    let value = app.with_store(move |store| Ok(store.setting(&name)?)).await?;
    Ok(Json(json!({ "value": value })))
}

#[derive(Deserialize)]
pub struct Setting {
    value: String,
}

pub async fn set_setting(
    State(app): State<AppState>,
    Path(name): Path<String>,
    Json(body): Json<Setting>,
) -> Result<StatusCode> {
    check_setting(&name)?;
    app.with_store(move |store| Ok(store.set_setting(&name, &body.value)?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sends events as lines of JSON while they happen. Dropping the response stops the work.
fn stream(receiver: mpsc::Receiver<Event>, history: Option<Recorder>) -> Response {
    let state = (receiver, history);
    let lines = futures_util::stream::unfold(state, |(mut receiver, mut history)| async move {
        let mut events = Vec::with_capacity(QUEUE);
        if receiver.recv_many(&mut events, QUEUE).await == 0 {
            return None;
        }
        let mut bytes = Vec::new();
        for event in &events {
            if let Some(history) = &mut history {
                history.observe(event);
            }
            bytes.extend(event.to_line());
        }
        Some((Ok::<_, Infallible>(bytes), (receiver, history)))
    });
    ([(header::CONTENT_TYPE, "application/x-ndjson")], Body::from_stream(lines)).into_response()
}

/// Adds each statement of a run to the history when it ends.
struct Recorder {
    store: Arc<Store>,
    connection_id: String,
    running: Option<String>,
}

impl Recorder {
    fn observe(&mut self, event: &Event) {
        match event {
            Event::Statement { sql, .. } => self.running = Some(sql.clone()),
            Event::Done { ms, .. } => self.record(Some(*ms as i64), None),
            Event::Failed { error, .. } => self.record(None, Some(error.message.clone())),
            _ => {}
        }
    }

    fn record(&mut self, ms: Option<i64>, error: Option<String>) {
        let Some(sql) = self.running.take() else { return };
        let (store, connection_id) = (self.store.clone(), self.connection_id.clone());
        tokio::task::spawn_blocking(move || {
            if let Err(e) = store.add_history(&connection_id, &sql, ms, error.as_deref()) {
                eprintln!("Cannot save history: {e}");
            }
        });
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.record(None, Some("Stopped before it finished.".into()));
    }
}
