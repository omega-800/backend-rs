use chrono::NaiveDateTime;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct Plan {
    pub id: Uuid,
    pub group_version_id: Uuid,
    pub name: String,
    pub content: String,
    pub public_slug: Option<String>,
    pub bookmark: bool,
    pub created_at: NaiveDateTime,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub clerk_id: String,
    pub email: String,
}

pub use crate::schemas::{PlanCreate, PlanRead, PlanUpdate};
