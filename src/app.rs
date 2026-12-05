use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::header::HeaderValue;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde_json::json;
use sqlx::PgPool;
use tower_http::cors::CorsLayer;

use crate::auth::{AuthUser, JwksCache, TestAuth};
use crate::config::Config;
use crate::db;
use crate::error::ApiError;
use crate::schemas::{PlanCreate, PlanUpdate};
use crate::services;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub jwks: Arc<JwksCache>,
    pub http: reqwest::Client,
    pub test_auth: Option<TestAuth>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Arc<Config>) -> Self {
        Self {
            pool,
            config,
            jwks: JwksCache::new(),
            http: reqwest::Client::new(),
            test_auth: None,
        }
    }
}

fn cors_layer(parties: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = parties
        .iter()
        .filter_map(|p| HeaderValue::from_str(p).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_credentials(true)
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PATCH,
            axum::http::Method::DELETE,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::AUTHORIZATION,
        ])
}

pub fn build_router(state: AppState) -> Router {
    let cors = cors_layer(&state.config.authorized_parties);

    Router::new()
        .route("/", get(root))
        .route("/config", get(get_config))
        .route("/plans", get(list_plans).post(create_plan))
        .route("/plans/shared/{public_slug}", get(get_shared_plan))
        .route("/plans/history/{plan_id}", get(get_plan_history))
        .route("/plans/{plan_id}/update", post(update_plan))
        .route("/plans/{plan_id}", delete(delete_plan))
        .route("/plans/bookmark/{plan_id}", patch(bookmark_plan))
        .layer(cors)
        .with_state(state)
}

async fn root() -> Json<serde_json::Value> {
    Json(json!({ "message": "OSTDependency backend" }))
}

async fn get_config(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({ "clerkPublishableKey": state.config.clerk_publishable_key }))
}

async fn list_plans(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plans = services::get_plans(&state.pool, user.id)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "plans": plans })))
}

async fn get_shared_plan(
    State(state): State<AppState>,
    Path(public_slug): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plan = services::get_plan_by_public_slug(&state.pool, &public_slug)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!(plan)))
}

async fn get_plan_history(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(plan_id): Path<uuid::Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let plans = services::get_plan_history(&state.pool, plan_id)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(json!({ "plans": plans })))
}

async fn create_plan(
    State(state): State<AppState>,
    user: AuthUser,
    Json(plan_data): Json<PlanCreate>,
) -> Result<impl IntoResponse, ApiError> {
    let plan = services::write_plan(&state.pool, user.id, &plan_data)
        .await
        .map_err(ApiError::from)?;
    Ok((StatusCode::CREATED, Json(json!(plan))))
}

async fn update_plan(
    State(state): State<AppState>,
    user: AuthUser,
    Path(plan_id): Path<uuid::Uuid>,
    Json(plan_data): Json<PlanUpdate>,
) -> Result<impl IntoResponse, ApiError> {
    let plan = services::update_plan(&state.pool, user.id, plan_id, &plan_data)
        .await
        .map_err(ApiError::from)?;
    Ok((StatusCode::CREATED, Json(json!(plan))))
}

async fn delete_plan(
    State(state): State<AppState>,
    user: AuthUser,
    Path(plan_id): Path<uuid::Uuid>,
) -> Result<StatusCode, ApiError> {
    services::delete_plan(&state.pool, user.id, plan_id)
        .await
        .map_err(ApiError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn bookmark_plan(
    State(state): State<AppState>,
    user: AuthUser,
    Path(plan_id): Path<uuid::Uuid>,
) -> Result<StatusCode, ApiError> {
    services::bookmark_plan(&state.pool, user.id, plan_id)
        .await
        .map_err(ApiError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn init_and_build(config: Arc<Config>) -> Result<Router, sqlx::Error> {
    let pool = db::connect(&config).await?;
    db::init_schema(&pool).await?;
    let state = AppState::new(pool, config);
    Ok(build_router(state))
}
