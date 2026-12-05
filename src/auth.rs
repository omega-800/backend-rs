use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sqlx::PgPool;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::ApiError;

/// Injected user used by tests to bypass Clerk authentication.
#[derive(Debug, Clone)]
pub struct TestAuth {
    pub clerk_id: String,
    pub email: String,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub clerk_id: String,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    #[serde(default)]
    azp: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
struct JwkSet {
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize, Clone)]
struct Jwk {
    kid: Option<String>,
    alg: Option<String>,
    n: Option<String>,
    e: Option<String>,
    x: Option<String>,
    y: Option<String>,
}

pub struct JwksCache {
    inner: RwLock<Option<(String, Instant, JwkSet)>>,
}

impl JwksCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: RwLock::new(None),
        })
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(test_auth) = &state.test_auth {
            let user = ensure_user(&state.pool, &test_auth.clerk_id, &test_auth.email).await?;
            return Ok(AuthUser {
                id: user.id,
                clerk_id: user.clerk_id,
            });
        }

        let authorization = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| ApiError::unauthorized("Authorization header missing"))?;

        let token = authorization
            .strip_prefix("Bearer ")
            .ok_or_else(|| ApiError::unauthorized("Authorization header missing"))?;

        let clerk_id = verify_and_resolve_token(state, token).await?;

        let user = get_user_by_clerk_id(&state.pool, &clerk_id).await?;
        let user = match user {
            Some(u) => u,
            None => {
                let email = fetch_clerk_user_email(state, &clerk_id).await?;
                create_user(&state.pool, &clerk_id, &email).await?
            }
        };

        Ok(AuthUser {
            id: user.id,
            clerk_id: user.clerk_id,
        })
    }
}

async fn verify_and_resolve_token(state: &AppState, token: &str) -> Result<String, ApiError> {
    let header =
        jsonwebtoken::decode_header(token).map_err(|_| ApiError::unauthorized("Unauthorized"))?;
    let kid = header
        .kid
        .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;

    let claims: Claims = decode_payload(token)?;
    let iss = claims.iss.clone();

    let jwks = fetch_jwks(state, &iss).await?;
    let key = jwks
        .keys
        .iter()
        .find(|k| k.kid.as_deref() == Some(kid.as_str()))
        .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;

    let algorithm = match key.alg.as_deref().unwrap_or("RS256") {
        "RS256" | "PS256" => Algorithm::RS256,
        "ES256" => Algorithm::ES256,
        other => {
            return Err(ApiError::unauthorized(format!(
                "Unsupported algorithm: {other}"
            )));
        }
    };

    let decoding_key = match algorithm {
        Algorithm::RS256 => {
            let n = key
                .n
                .as_deref()
                .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;
            let e = key
                .e
                .as_deref()
                .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;
            DecodingKey::from_rsa_components(n, e)
                .map_err(|_| ApiError::unauthorized("Unauthorized"))?
        }
        Algorithm::ES256 => {
            let x = key
                .x
                .as_deref()
                .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;
            let y = key
                .y
                .as_deref()
                .ok_or_else(|| ApiError::unauthorized("Unauthorized"))?;
            DecodingKey::from_ec_components(x, y)
                .map_err(|_| ApiError::unauthorized("Unauthorized"))?
        }
        _ => return Err(ApiError::unauthorized("Unauthorized")),
    };

    let mut validation = Validation::new(algorithm);
    validation.set_issuer(&[iss.as_str()]);

    let decoded = jsonwebtoken::decode::<Claims>(token, &decoding_key, &validation)
        .map_err(|_| ApiError::unauthorized("Unauthorized"))?;

    let azp = decoded.claims.azp.as_deref();
    match azp {
        Some(party) if state.config.authorized_parties.iter().any(|p| p == party) => {}
        _ => return Err(ApiError::unauthorized("Unauthorized")),
    }

    Ok(decoded.claims.sub)
}

fn decode_payload(token: &str) -> Result<Claims, ApiError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(ApiError::unauthorized("Unauthorized"));
    }
    let payload = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| ApiError::unauthorized("Unauthorized"))?;
    serde_json::from_slice(&payload).map_err(|_| ApiError::unauthorized("Unauthorized"))
}

async fn fetch_jwks(state: &AppState, iss: &str) -> Result<JwkSet, ApiError> {
    const CACHE_TTL: Duration = Duration::from_secs(10 * 60);

    {
        let guard = state.jwks.inner.read().await;
        if let Some((cached_iss, fetched_at, set)) = &*guard {
            if cached_iss == iss && fetched_at.elapsed() < CACHE_TTL {
                return Ok(set.clone());
            }
        }
    }

    let url = format!("{iss}/.well-known/jwks.json");
    let resp = state
        .http
        .get(&url)
        .send()
        .await
        .map_err(|_| ApiError::unauthorized("Unauthorized"))?;

    if !resp.status().is_success() {
        return Err(ApiError::unauthorized("Unauthorized"));
    }

    let jwks: JwkSet = resp
        .json()
        .await
        .map_err(|_| ApiError::unauthorized("Unauthorized"))?;

    let mut guard = state.jwks.inner.write().await;
    *guard = Some((iss.to_string(), Instant::now(), jwks.clone()));
    Ok(jwks)
}

async fn fetch_clerk_user_email(state: &AppState, clerk_id: &str) -> Result<String, ApiError> {
    let url = format!("https://api.clerk.com/v1/users/{clerk_id}");
    let resp = state
        .http
        .get(&url)
        .header(
            "Authorization",
            format!("Bearer {}", state.config.clerk_secret_key),
        )
        .send()
        .await
        .map_err(|_| ApiError::unauthorized("User not found"))?;

    if !resp.status().is_success() {
        return Err(ApiError::unauthorized("User not found"));
    }

    #[derive(Debug, Deserialize)]
    struct ClerkUser {
        email_addresses: Vec<ClerkEmail>,
    }
    #[derive(Debug, Deserialize)]
    struct ClerkEmail {
        email_address: String,
    }

    let user: ClerkUser = resp
        .json()
        .await
        .map_err(|_| ApiError::unauthorized("User not found"))?;

    user.email_addresses
        .first()
        .map(|e| e.email_address.clone())
        .ok_or_else(|| ApiError::unauthorized("User not found"))
}

async fn ensure_user(
    pool: &PgPool,
    clerk_id: &str,
    email: &str,
) -> Result<crate::models::User, ApiError> {
    if let Some(user) = get_user_by_clerk_id(pool, clerk_id).await? {
        return Ok(user);
    }
    create_user(pool, clerk_id, email).await
}

async fn get_user_by_clerk_id(
    pool: &PgPool,
    clerk_id: &str,
) -> Result<Option<crate::models::User>, ApiError> {
    sqlx::query_as::<_, crate::models::User>(
        r#"SELECT id, clerk_id, email FROM "user" WHERE clerk_id = $1"#,
    )
    .bind(clerk_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| {
        ApiError::internal(format!(
            "Failed to access the database. Please report to page-admin ({e})"
        ))
    })
}

async fn create_user(
    pool: &PgPool,
    clerk_id: &str,
    email: &str,
) -> Result<crate::models::User, ApiError> {
    let id = Uuid::new_v4();
    sqlx::query_as::<_, crate::models::User>(
        r#"INSERT INTO "user" (id, clerk_id, email) VALUES ($1, $2, $3) RETURNING id, clerk_id, email"#,
    )
    .bind(id)
    .bind(clerk_id)
    .bind(email)
    .fetch_one(pool)
    .await
    .map_err(|e| ApiError::internal(format!("Failed to access the database. Please report to page-admin ({e})")))
}
