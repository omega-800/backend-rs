use std::sync::Arc;

use sqlx::postgres::{PgPool, PgPoolOptions};

use crate::config::Config;

pub async fn connect(config: &Config) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url())
        .await
}

pub fn connect_lazy(config: &Config) -> PgPool {
    PgPoolOptions::new()
        .max_connections(10)
        .connect_lazy(&config.database_url())
        .expect("failed to create database pool")
}

pub async fn init_schema(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS "user" (
            id UUID PRIMARY KEY,
            clerk_id VARCHAR NOT NULL,
            email VARCHAR NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS "plan" (
            id UUID PRIMARY KEY,
            group_version_id UUID NOT NULL,
            name VARCHAR NOT NULL,
            content VARCHAR NOT NULL,
            public_slug VARCHAR,
            bookmark BOOLEAN NOT NULL DEFAULT false,
            created_at TIMESTAMP WITHOUT TIME ZONE NOT NULL,
            user_id UUID NOT NULL REFERENCES "user"(id)
        );
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn drop_tables(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(r#"DROP TABLE IF EXISTS "plan";"#)
        .execute(pool)
        .await?;
    sqlx::query(r#"DROP TABLE IF EXISTS "user";"#)
        .execute(pool)
        .await?;
    Ok(())
}

pub fn pool_from_parts(
    user: String,
    password: String,
    host: String,
    port: String,
    db: String,
) -> PgPool {
    let config = Config::new(
        user,
        password,
        host,
        port,
        db,
        vec![],
        String::new(),
        String::new(),
    );
    connect_lazy(&config)
}

pub fn pool_from_config(config: &Arc<Config>) -> PgPool {
    connect_lazy(config)
}
