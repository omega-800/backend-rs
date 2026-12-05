use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Config {
    pub postgres_user: String,
    pub postgres_password: String,
    pub postgres_host: String,
    pub postgres_port: String,
    pub postgres_db: String,
    pub authorized_parties: Vec<String>,
    pub clerk_secret_key: String,
    pub clerk_publishable_key: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            postgres_user: std::env::var("POSTGRES_USER").unwrap_or_default(),
            postgres_password: std::env::var("POSTGRES_PASSWORD").unwrap_or_default(),
            postgres_host: std::env::var("POSTGRES_HOST").unwrap_or_default(),
            postgres_port: std::env::var("POSTGRES_PORT").unwrap_or_default(),
            postgres_db: std::env::var("POSTGRES_DB").unwrap_or_default(),
            authorized_parties: std::env::var("AUTHORIZED_PARTIES")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            clerk_secret_key: std::env::var("CLERK_SECRET_KEY").unwrap_or_default(),
            clerk_publishable_key: std::env::var("CLERK_PUBLISHABLE_KEY").unwrap_or_default(),
        }
    }

    pub fn database_url(&self) -> String {
        format!(
            "postgres://{}:{}@{}:{}/{}",
            self.postgres_user,
            self.postgres_password,
            self.postgres_host,
            self.postgres_port,
            self.postgres_db
        )
    }
}

impl Config {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        postgres_user: String,
        postgres_password: String,
        postgres_host: String,
        postgres_port: String,
        postgres_db: String,
        authorized_parties: Vec<String>,
        clerk_secret_key: String,
        clerk_publishable_key: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            postgres_user,
            postgres_password,
            postgres_host,
            postgres_port,
            postgres_db,
            authorized_parties,
            clerk_secret_key,
            clerk_publishable_key,
        })
    }
}
