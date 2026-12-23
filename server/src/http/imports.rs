use super::{connections::resolve, tabs::to_the_end};
use crate::{
    AppState,
    error::ApiError,
    import::{
        Broken, Format, Reader, Value,
        csv::guess_delimiter,
        detect::{Detector, Kind},
    },
    pg::import::{Import, ImportFail, Request},
};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

/// The largest part of a file.
pub const PART_LIMIT: usize = 8 * 1024 * 1024;
const PREVIEW_ROWS: usize = 100;
/// How much a preview reads before it looks whether it has enough rows.
const PREVIEW_SLICE: usize = 4096;

type Result<T> = std::result::Result<T, ApiError>;

#[derive(Deserialize)]
pub struct Start {
    format: Format,
    /// The first part of the file.
    text: String,
    /// Whether nothing comes after it.
    last: bool,
}

#[derive(Default, Serialize)]
pub struct Preview {
    columns: Vec<Column>,
    rows: Vec<Row>,
    broken: Option<Broken>,
    /// The likeliest one of a CSV file, whatever was chosen.
    delimiter: Option<char>,
}

#[derive(Serialize)]
struct Column {
    name: String,
    kind: Kind,
}

#[derive(Serialize)]
struct Row {
    row: u64,
    line: u64,
    values: Option<Vec<Option<String>>>,
    error: Option<String>,
}

pub async fn preview(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(start): Json<Start>,
) -> Result<Json<Preview>> {
    resolve(&app, &id).await?;
    Ok(Json(read_start(&start).map_err(ApiError::invalid)?))
}

/// Reads the first rows. Names and mistakes that come after them are left out.
fn read_start(start: &Start) -> std::result::Result<Preview, String> {
    let mut reader = Reader::new(&start.format)?;
    let mut preview = Preview::default();
    let quote = match &start.format {
        Format::Csv(csv) => Some(csv.quote),
        Format::Json | Format::Jsonl => None,
    };
    preview.delimiter = quote.map(|quote| guess_delimiter(start.text.as_bytes(), quote));
    let mut detectors: Vec<Detector> = Vec::new();
    let mut names = Vec::new();
    let mut add = |known: &[String], row: crate::import::Row| {
        if preview.rows.len() == PREVIEW_ROWS {
            return;
        }
        for name in known.iter().skip(names.len()) {
            names.push(name.clone());
            detectors.push(Detector::new(quote.is_none()));
        }
        let (values, error) = match row.values {
            Ok(values) => {
                detectors.iter_mut().zip(&values).for_each(|(detector, value)| detector.add(value));
                (Some(values.into_iter().map(text).collect()), None)
            }
            Err(message) => (None, Some(message)),
        };
        preview.rows.push(Row { row: row.number, line: row.line, values, error });
    };
    let mut result = Ok(());
    let mut count = 0;
    for slice in start.text.as_bytes().chunks(PREVIEW_SLICE) {
        result = reader.push(slice, |known, row| {
            count += 1;
            add(known, row);
        });
        if result.is_err() || count >= PREVIEW_ROWS {
            break;
        }
    }
    if result.is_ok() && count < PREVIEW_ROWS && start.last {
        result = reader.finish(|known, row| {
            count += 1;
            add(known, row);
        });
    }
    if count < PREVIEW_ROWS {
        preview.broken = result.err();
        // A CSV file may have names but no rows.
        names = reader.columns().to_vec();
    }
    // Objects that came before a new name have no value for it.
    for values in preview.rows.iter_mut().filter_map(|row| row.values.as_mut()) {
        values.resize(names.len(), None);
    }
    let kinds = detectors.iter().map(Detector::kind).chain(std::iter::repeat(Kind::Text));
    preview.columns =
        names.into_iter().zip(kinds).map(|(name, kind)| Column { name, kind }).collect();
    Ok(preview)
}

fn text(value: Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Text(text) | Value::Number(text) | Value::Json(text) => Some(text),
        Value::Bool(value) => Some(value.to_string()),
    }
}

pub async fn begin(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(request): Json<Request>,
) -> Result<Response> {
    let config = resolve(&app, &id).await?;
    let import = match Import::begin(&config, request).await {
        Ok(import) => import,
        Err(fail) => return Ok(failure(fail)),
    };
    let sql = import.sql().to_owned();
    let id = app.imports.add(import).map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(json!({ "id": id, "sql": sql })).into_response())
}

/// Takes one part of the file. The first has the number 0.
pub async fn part(
    State(app): State<AppState>,
    Path((id, number)): Path<(String, u64)>,
    part: Bytes,
) -> Result<Response> {
    let import = find(&app, &id)?;
    Ok(answer(to_the_end(async move { import.part(number, &part).await }).await?))
}

pub async fn finish(State(app): State<AppState>, Path(id): Path<String>) -> Result<Response> {
    let import = find(&app, &id)?;
    Ok(answer(to_the_end(async move { import.finish().await }).await?))
}

pub async fn cancel(State(app): State<AppState>, Path(id): Path<String>) -> Result<StatusCode> {
    let import = find(&app, &id)?;
    if !to_the_end(async move { import.cancel().await }).await? {
        let message = "This import can no longer be undone. Its rows were saved, or the connection \
                       was lost while Postgres was saving them.";
        return Err(ApiError::new(StatusCode::CONFLICT, "already_imported", message));
    }
    app.imports.remove(&id);
    Ok(StatusCode::NO_CONTENT)
}

fn find(app: &AppState, id: &str) -> Result<Arc<Import>> {
    app.imports.get(id).ok_or_else(ended)
}

fn ended() -> ApiError {
    let message = "This import has ended and cannot go on.";
    ApiError::new(StatusCode::GONE, "import_ended", message)
}

fn answer<T: Serialize>(result: std::result::Result<T, ImportFail>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(fail) => failure(fail),
    }
}

fn failure(fail: ImportFail) -> Response {
    let unprocessable = StatusCode::UNPROCESSABLE_ENTITY;
    let (error, more) = match fail {
        ImportFail::Pg(fail) => (fail.into(), None),
        ImportFail::Refused(message) => (ApiError::invalid(message), None),
        ImportFail::Ended => (ended(), None),
        ImportFail::Broken(broken) => {
            let message = format!("Line {}: {}", broken.line, broken.message);
            let error = ApiError::new(unprocessable, "broken_file", message);
            (error, Some(("broken", json!(broken))))
        }
        ImportFail::Invalid(problems) => {
            let rows = if problems.rows == 1 { "row is" } else { "rows are" };
            let message = format!("{} {rows} invalid, so nothing was imported.", problems.rows);
            let error = ApiError::new(unprocessable, "invalid_rows", message);
            (error, Some(("problems", json!(problems))))
        }
        ImportFail::OutOfOrder { expected } => {
            let message = format!("Part {expected} of the file must come next.");
            let error = ApiError::new(StatusCode::CONFLICT, "out_of_order", message);
            (error, Some(("expected", json!(expected))))
        }
    };
    let mut body = error.body();
    if let Some((name, value)) = more {
        body[name] = value;
    }
    (error.status, Json(body)).into_response()
}
