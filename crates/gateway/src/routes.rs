use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use limen_common::types::{JobRequest, JobResponse};
use limen_feature::{FileFeatureProvider, evaluate_segment};
use serde_json::json;
use std::sync::Arc;

use crate::registry::SegmentRegistry;

#[derive(Clone)]
pub struct AppState {
    registry: Arc<SegmentRegistry>,
    profile_path: Arc<String>,
}

impl AppState {
    pub fn new(registry: Arc<SegmentRegistry>, profile_path: impl Into<String>) -> Self {
        Self {
            registry,
            profile_path: Arc::new(profile_path.into()),
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/segment/list", get(segment_list))
        .route("/segment/evaluate", post(segment_evaluate))
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn segment_list(State(state): State<AppState>) -> Json<serde_json::Value> {
    let ids = state.registry.list_ids();
    Json(json!({ "segments": ids }))
}

async fn segment_evaluate(
    State(state): State<AppState>,
    Json(req): Json<JobRequest>,
) -> Result<Json<JobResponse>, ApiError> {
    let def = state
        .registry
        .get(&req.segment_id)
        .ok_or_else(|| ApiError::bad_request("unknown segment_id"))?;

    let provider = FileFeatureProvider::new(state.profile_path.as_str());
    let matched = evaluate_segment(def, &provider).map_err(ApiError::internal)?;

    Ok(Json(JobResponse { is_match: matched }))
}

struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    fn internal(err: anyhow::Error) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: err.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(json!({ "error": self.message }));
        (self.status, body).into_response()
    }
}
