use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Local;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::ApiError;
use crate::models::Plan;
use crate::schemas::{PlanCreate, PlanRead, PlanUpdate};

pub enum PlanError {
    NotFound(String),
    Db(sqlx::Error),
    Internal(String),
}

impl From<PlanError> for ApiError {
    fn from(e: PlanError) -> Self {
        match e {
            PlanError::NotFound(m) => ApiError::NotFound(m),
            PlanError::Db(e) => ApiError::Internal(format!(
                "Failed to access the database. Please report to page-admin ({e})"
            )),
            PlanError::Internal(m) => ApiError::Internal(m),
        }
    }
}

pub fn create_public_slug(group_id: Uuid) -> String {
    URL_SAFE_NO_PAD.encode(group_id.as_bytes())
}

fn to_read(p: &Plan) -> PlanRead {
    PlanRead {
        id: p.id,
        group_version_id: p.group_version_id,
        name: p.name.clone(),
        content: p.content.clone(),
        public_slug: p.public_slug.clone(),
        bookmark: p.bookmark,
        created_at: p.created_at,
        user_id: p.user_id,
    }
}

pub async fn get_plans(pool: &PgPool, user_id: Uuid) -> Result<Vec<PlanRead>, PlanError> {
    let plans = sqlx::query_as::<_, Plan>(
        r#"
        SELECT p.id, p.group_version_id, p.name, p.content, p.public_slug, p.bookmark, p.created_at, p.user_id
        FROM "plan" p
        JOIN (
            SELECT group_version_id, MAX(created_at) AS max_created_at
            FROM "plan"
            WHERE user_id = $1
            GROUP BY group_version_id
        ) sub
        ON p.group_version_id = sub.group_version_id AND p.created_at = sub.max_created_at
        WHERE p.user_id = $1
        ORDER BY p.bookmark DESC, p.name
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(PlanError::Db)?;

    Ok(plans.iter().map(to_read).collect())
}

pub async fn get_plan_by_public_slug(
    pool: &PgPool,
    public_slug: &str,
) -> Result<PlanRead, PlanError> {
    let plan = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan"
        WHERE public_slug = $1
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(public_slug)
    .fetch_optional(pool)
    .await
    .map_err(PlanError::Db)?;

    match plan {
        Some(p) => Ok(to_read(&p)),
        None => Err(PlanError::NotFound("Plan not found".to_string())),
    }
}

pub async fn get_plan_history(pool: &PgPool, plan_id: Uuid) -> Result<Vec<PlanRead>, PlanError> {
    let current_plan = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan" WHERE id = $1
        "#,
    )
    .bind(plan_id)
    .fetch_optional(pool)
    .await
    .map_err(PlanError::Db)?;

    let group_version_id = current_plan
        .ok_or_else(|| {
            PlanError::Internal("Failed to get plans. Please report to page-admin".to_string())
        })?
        .group_version_id;

    let plans = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan"
        WHERE group_version_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(group_version_id)
    .fetch_all(pool)
    .await
    .map_err(PlanError::Db)?;

    Ok(plans.iter().map(to_read).collect())
}

pub async fn write_plan(
    pool: &PgPool,
    user_id: Uuid,
    plan_data: &PlanCreate,
) -> Result<PlanRead, PlanError> {
    let id = Uuid::new_v4();
    let group_version_id = Uuid::new_v4();
    let public_slug = create_public_slug(group_version_id);
    let created_at = Local::now().naive_local();

    let plan = sqlx::query_as::<_, Plan>(
        r#"
        INSERT INTO "plan" (id, group_version_id, name, content, public_slug, bookmark, created_at, user_id)
        VALUES ($1, $2, $3, $4, $5, false, $6, $7)
        RETURNING id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        "#,
    )
    .bind(id)
    .bind(group_version_id)
    .bind(&plan_data.name)
    .bind(&plan_data.content)
    .bind(&public_slug)
    .bind(created_at)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(PlanError::Db)?;

    Ok(to_read(&plan))
}

pub async fn update_plan(
    pool: &PgPool,
    user_id: Uuid,
    plan_id: Uuid,
    plan_data: &PlanUpdate,
) -> Result<PlanRead, PlanError> {
    let current_plan = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan" WHERE id = $1
        "#,
    )
    .bind(plan_id)
    .fetch_optional(pool)
    .await
    .map_err(PlanError::Db)?;

    let current = current_plan.ok_or_else(|| {
        PlanError::Internal("Failed to create plan. Please report to page-admin".to_string())
    })?;

    let id = Uuid::new_v4();
    let created_at = Local::now().naive_local();

    let plan = sqlx::query_as::<_, Plan>(
        r#"
        INSERT INTO "plan" (id, group_version_id, name, content, public_slug, bookmark, created_at, user_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        "#,
    )
    .bind(id)
    .bind(current.group_version_id)
    .bind(&current.name)
    .bind(&plan_data.content)
    .bind(&current.public_slug)
    .bind(current.bookmark)
    .bind(created_at)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .map_err(PlanError::Db)?;

    Ok(to_read(&plan))
}

pub async fn delete_plan(pool: &PgPool, user_id: Uuid, plan_id: Uuid) -> Result<(), PlanError> {
    let current_plan = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan" WHERE id = $1
        "#,
    )
    .bind(plan_id)
    .fetch_optional(pool)
    .await
    .map_err(PlanError::Db)?;

    match current_plan {
        Some(p) if p.user_id == user_id => {
            sqlx::query(r#"DELETE FROM "plan" WHERE group_version_id = $1"#)
                .bind(p.group_version_id)
                .execute(pool)
                .await
                .map_err(PlanError::Db)?;
            Ok(())
        }
        _ => Err(PlanError::NotFound(
            "Plan not found or access denied".to_string(),
        )),
    }
}

pub async fn bookmark_plan(pool: &PgPool, user_id: Uuid, plan_id: Uuid) -> Result<(), PlanError> {
    let plan = sqlx::query_as::<_, Plan>(
        r#"
        SELECT id, group_version_id, name, content, public_slug, bookmark, created_at, user_id
        FROM "plan" WHERE id = $1
        "#,
    )
    .bind(plan_id)
    .fetch_optional(pool)
    .await
    .map_err(PlanError::Db)?;

    match plan {
        Some(p) if p.user_id == user_id => {
            sqlx::query(r#"UPDATE "plan" SET bookmark = $1 WHERE id = $2"#)
                .bind(!p.bookmark)
                .bind(p.id)
                .execute(pool)
                .await
                .map_err(PlanError::Db)?;
            Ok(())
        }
        Some(_) => Err(PlanError::NotFound(
            "Plan not found or access denied".to_string(),
        )),
        None => Err(PlanError::NotFound(format!("Plan {plan_id} not found."))),
    }
}
