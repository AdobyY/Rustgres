use super::connections::resolve;
use crate::{
    AppState,
    error::ApiError,
    pg::catalog::{self, Class, CompletionTable, Details, Object, Schema},
};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;
use std::sync::Arc;
use tokio_postgres::Client;

const SEARCH_LIMIT: u32 = 200;

type Result<T> = std::result::Result<T, ApiError>;

async fn client(app: &AppState, id: &str) -> Result<Arc<Client>> {
    let config = resolve(app, id).await?;
    Ok(app.catalogs.client(id, &config).await?)
}

#[derive(Deserialize)]
pub struct Shown {
    #[serde(default)]
    system: bool,
}

pub async fn schemas(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(shown): Query<Shown>,
) -> Result<Json<Vec<Schema>>> {
    Ok(Json(catalog::schemas(&*client(&app, &id).await?, shown.system).await?))
}

#[derive(Deserialize)]
pub struct InSchema {
    schema: String,
}

pub async fn objects(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<InSchema>,
) -> Result<Json<Vec<Object>>> {
    Ok(Json(catalog::objects(&*client(&app, &id).await?, &query.schema).await?))
}

#[derive(Deserialize)]
pub struct Search {
    q: String,
    #[serde(default)]
    system: bool,
}

pub async fn search(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<Search>,
) -> Result<Json<Vec<Object>>> {
    let client = client(&app, &id).await?;
    Ok(Json(catalog::search(&client, &query.q, query.system, SEARCH_LIMIT).await?))
}

pub async fn completion(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<InSchema>,
) -> Result<Json<Vec<CompletionTable>>> {
    Ok(Json(catalog::completion(&*client(&app, &id).await?, &query.schema).await?))
}

#[derive(Deserialize)]
pub struct Which {
    kind: String,
    oid: u32,
}

pub async fn details(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Query(which): Query<Which>,
) -> Result<Json<Details>> {
    let class = Class::of(&which.kind).ok_or_else(|| ApiError::invalid("Unknown kind."))?;
    let found = catalog::details(&*client(&app, &id).await?, class, which.oid).await?;
    found.map(Json).ok_or_else(|| ApiError::not_found("The object"))
}
