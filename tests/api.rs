use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use sqlx::PgPool;
use tokio::sync::Mutex;
use tower::ServiceExt;

use backend::app::{build_router, AppState};
use backend::auth::{JwksCache, TestAuth};
use backend::config::Config;
use backend::db;
use serde_json::Value;

const PG_USER: &str = "postgres";
const PG_PASSWORD: &str = "postgres";
const PG_HOST: &str = "localhost";
const PG_PORT: &str = "55432";
const PG_DB: &str = "postgres";
const CLERK_ID: &str = "test_clerk_id";

static LOCK: Mutex<()> = Mutex::const_new(());

fn config() -> Arc<Config> {
    Config::new(
        PG_USER.to_string(),
        PG_PASSWORD.to_string(),
        PG_HOST.to_string(),
        PG_PORT.to_string(),
        PG_DB.to_string(),
        vec!["http://localhost:5173".to_string()],
        "secret".to_string(),
        "pk_test_key".to_string(),
    )
}

async fn setup() -> (PgPool, Router) {
    let cfg = config();
    let url = cfg.database_url();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .expect("connect to test postgres");

    db::drop_tables(&pool).await.expect("drop tables");
    db::init_schema(&pool).await.expect("init schema");

    let state = AppState {
        pool: pool.clone(),
        config: cfg.clone(),
        jwks: JwksCache::new(),
        http: reqwest::Client::new(),
        test_auth: Some(TestAuth {
            clerk_id: CLERK_ID.to_string(),
            email: "test@email.com".to_string(),
        }),
    };

    (pool, build_router(state))
}

async fn send(router: &Router, method: &str, uri: &str, body: Option<&str>) -> Response<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder
            .header("content-type", "application/json")
            .header("authorization", "Bearer test");
    }
    let req = match body {
        Some(b) => builder.body(Body::from(b.to_string())).unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    router.clone().oneshot(req).await.unwrap()
}

async fn json(resp: Response<Body>) -> Value {
    let bytes = axum::body::to_bytes(resp.into_body(), 10 * 1024 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn test_root_endpoint() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;
    let resp = send(&router, "GET", "/", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        json(resp).await,
        serde_json::json!({"message": "OSTDependency backend"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_config_endpoint() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;
    let resp = send(&router, "GET", "/config", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        json(resp).await,
        serde_json::json!({"clerkPublishableKey": "pk_test_key"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_get_plans_empty() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;
    let resp = send(&router, "GET", "/plans", None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let data = json(resp).await;
    assert_eq!(data["plans"].as_array().unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_create_and_read_plan_flow() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;

    // Create
    let body = r#"{"name": "Test Plan", "content": "Test Content"}"#;
    let resp = send(&router, "POST", "/plans", Some(body)).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created = json(resp).await;
    assert_eq!(created["name"], "Test Plan");
    assert_eq!(created["content"], "Test Content");
    assert_eq!(created["bookmark"], false);
    let plan_id = created["id"].as_str().unwrap().to_string();
    let public_slug = created["public_slug"].as_str().unwrap().to_string();
    assert!(!public_slug.is_empty());
    assert!(created["created_at"].is_string());
    assert!(created["group_version_id"].is_string());
    assert!(created["user_id"].is_string());

    // List
    let resp = send(&router, "GET", "/plans", None).await;
    let data = json(resp).await;
    assert_eq!(data["plans"].as_array().unwrap().len(), 1);
    assert_eq!(data["plans"][0]["name"], "Test Plan");

    // Shared
    let resp = send(
        &router,
        "GET",
        &format!("/plans/shared/{public_slug}"),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let shared = json(resp).await;
    assert_eq!(shared["name"], "Test Plan");
    assert_eq!(shared["content"], "Test Content");

    // Shared not found
    let resp = send(&router, "GET", "/plans/shared/nonexistentslug", None).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Bookmark
    let resp = send(
        &router,
        "PATCH",
        &format!("/plans/bookmark/{plan_id}"),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Bookmark nonexistent
    let resp = send(
        &router,
        "PATCH",
        &format!("/plans/bookmark/{}", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Update
    let update = r#"{"content": "New Content"}"#;
    let resp = send(
        &router,
        "POST",
        &format!("/plans/{plan_id}/update"),
        Some(update),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let updated = json(resp).await;
    assert_eq!(updated["content"], "New Content");
    assert_ne!(updated["id"].as_str().unwrap(), plan_id);

    // History should contain >= 2 versions
    let new_id = updated["id"].as_str().unwrap();
    let resp = send(&router, "GET", &format!("/plans/history/{new_id}"), None).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let hist = json(resp).await;
    assert!(hist["plans"].as_array().unwrap().len() >= 2);

    // Delete
    let resp = send(&router, "DELETE", &format!("/plans/{plan_id}"), None).await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Delete nonexistent
    let resp = send(
        &router,
        "DELETE",
        &format!("/plans/{}", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // List should be empty now
    let resp = send(&router, "GET", "/plans", None).await;
    let data = json(resp).await;
    assert_eq!(data["plans"].as_array().unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_create_invalid_plan() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;
    let body = r#"{"name": "Test Plan"}"#;
    let resp = send(&router, "POST", "/plans", Some(body)).await;
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test(flavor = "multi_thread")]
async fn test_bookmark_plan_twice() {
    let _g = LOCK.lock().await;
    let (_pool, router) = setup().await;
    let body = r#"{"name": "P", "content": "c"}"#;
    let resp = send(&router, "POST", "/plans", Some(body)).await;
    let plan_id = json(resp).await["id"].as_str().unwrap().to_string();

    let resp = send(
        &router,
        "PATCH",
        &format!("/plans/bookmark/{plan_id}"),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    let resp = send(
        &router,
        "PATCH",
        &format!("/plans/bookmark/{plan_id}"),
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
}
