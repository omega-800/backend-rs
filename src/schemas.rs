use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct PlanRead {
    pub id: Uuid,
    pub group_version_id: Uuid,
    pub name: String,
    pub content: String,
    pub public_slug: Option<String>,
    pub bookmark: bool,
    pub created_at: NaiveDateTime,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanCreate {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanUpdate {
    pub content: String,
}
