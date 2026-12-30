use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use crucible_core::{Resource, ResourceKind};
use serde::Deserialize;

use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/resources/:kind", get(list))
        .route("/resources/:kind/:name", put(apply).get(get_one).delete(delete_one))
        .with_state(state)
}

fn parse_kind(kind: &str) -> Result<ResourceKind, (StatusCode, String)> {
    ResourceKind::parse(kind).ok_or((StatusCode::BAD_REQUEST, format!("unknown kind '{kind}'")))
}

#[derive(Deserialize)]
pub struct ApplyBody {
    pub spec: serde_json::Value,
}

async fn apply(
    State(state): State<Arc<AppState>>,
    Path((kind, name)): Path<(String, String)>,
    Json(body): Json<ApplyBody>,
) -> Result<Json<Resource>, (StatusCode, String)> {
    let kind = parse_kind(&kind)?;
    let resource = state
        .store
        .apply(kind, &name, body.spec)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(resource))
}

async fn get_one(
    State(state): State<Arc<AppState>>,
    Path((kind, name)): Path<(String, String)>,
) -> Result<Json<Resource>, (StatusCode, String)> {
    let kind = parse_kind(&kind)?;
    match state.store.get(kind, &name).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))? {
        Some(resource) => Ok(Json(resource)),
        None => Err((StatusCode::NOT_FOUND, format!("{} '{}' not found", kind.as_str(), name))),
    }
}

async fn list(
    State(state): State<Arc<AppState>>,
    Path(kind): Path<String>,
) -> Result<Json<Vec<Resource>>, (StatusCode, String)> {
    let kind = parse_kind(&kind)?;
    let resources = state.store.list(kind).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(resources))
}

async fn delete_one(
    State(state): State<Arc<AppState>>,
    Path((kind, name)): Path<(String, String)>,
) -> Result<StatusCode, (StatusCode, String)> {
    let kind = parse_kind(&kind)?;
    state.store.mark_deleted(kind, &name).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::ACCEPTED)
}
