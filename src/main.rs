use std::sync::Arc;

use backend::app;
use backend::config::Config;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let config = Arc::new(Config::from_env());

    match app::init_and_build(config.clone()).await {
        Ok(app) => {
            let port = std::env::var("PORT").unwrap_or_else(|_| "8000".to_string());
            let addr = format!("0.0.0.0:{port}");
            let listener = tokio::net::TcpListener::bind(&addr)
                .await
                .expect("failed to bind address");
            println!("Listening on http://{addr}");
            axum::serve(listener, app).await.expect("server error");
        }
        Err(e) => {
            eprintln!("Failed to initialize backend: {e}");
            std::process::exit(1);
        }
    }
}
