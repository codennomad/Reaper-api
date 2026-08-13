mod auth;
mod config;
mod error;
mod models;
mod routes;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use tower_governor::{
    governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor, GovernorLayer,
};
use tower_http::{
    cors::CorsLayer, limit::RequestBodyLimitLayer, services::ServeDir, trace::TraceLayer,
};

use config::Inner;

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "service": "reaper-api" }))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "reaper_api=info,tower_http=warn".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .map_err(|_| anyhow::anyhow!("DATABASE_URL is required"))?;
    let jwt_secret = std::env::var("JWT_SECRET")
        .map_err(|_| anyhow::anyhow!("JWT_SECRET is required"))?;
    let admin_pin = env_or("ADMIN_PIN", "133742");
    let jwt_expires_days: i64 = env_or("JWT_EXPIRES_DAYS", "30").parse().unwrap_or(30);
    let upload_dir = env_or("UPLOAD_DIR", "./uploads");
    let host = env_or("HOST", "0.0.0.0");
    let port: u16 = env_or("PORT", "8012").parse().unwrap_or(8012);

    std::fs::create_dir_all(&upload_dir).ok();

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&db).await?;

    let state = Arc::new(Inner {
        db,
        jwt_secret,
        admin_pin,
        jwt_expires_days,
        upload_dir: upload_dir.clone(),
    });

    // Rate limiting (por IP). Atrás do Traefik/Cloudflare tunnel, então usamos
    // SmartIpKeyExtractor (lê X-Forwarded-For / X-Real-IP, cai pro peer IP se faltar).
    //
    // - `global`: teto geral pra toda a API — repõe 1 req a cada 200ms (~5 req/s
    //   sustentado) com estouro de 50. Segura floods nos contadores públicos
    //   (like/repost/view) sem atrapalhar navegação normal do feed.
    // - `login`: estrito, anti brute-force do PIN de admin — 5 tentativas de
    //   estouro e depois só 1 a cada 10s (~6/min).
    let global_governor = Arc::new(
        GovernorConfigBuilder::default()
            .per_millisecond(200)
            .burst_size(50)
            .key_extractor(SmartIpKeyExtractor)
            .finish()
            .expect("global governor config"),
    );
    let login_governor = Arc::new(
        GovernorConfigBuilder::default()
            .per_second(10)
            .burst_size(5)
            .key_extractor(SmartIpKeyExtractor)
            .finish()
            .expect("login governor config"),
    );

    // Limpeza periódica das entradas antigas dos buckets (senão a memória cresce
    // por IP visto). retain_recent() vem do RateLimiter do crate `governor`.
    {
        let global_limiter = global_governor.limiter().clone();
        let login_limiter = login_governor.limiter().clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                global_limiter.retain_recent();
                login_limiter.retain_recent();
            }
        });
    }

    let api = Router::new()
        .route(
            "/auth/login",
            post(routes::session::login).layer(GovernorLayer::new(login_governor.clone())),
        )
        .route("/auth/me", get(routes::session::me))
        .route(
            "/profile",
            get(routes::profile::get).put(routes::profile::update),
        )
        .route("/posts", get(routes::posts::list).post(routes::posts::create))
        .route(
            "/posts/{id}",
            get(routes::posts::get_one).delete(routes::posts::delete),
        )
        .route("/posts/{id}/thread", get(routes::posts::thread))
        .route("/posts/{id}/pin", post(routes::posts::set_pin))
        .route("/posts/{id}/like", post(routes::posts::like))
        .route("/posts/{id}/repost", post(routes::posts::repost))
        .route("/posts/{id}/view", post(routes::posts::view))
        .route("/hashtags/{tag}/posts", get(routes::posts::by_hashtag))
        .route("/media", post(routes::media::upload))
        .with_state(state.clone());

    let app = Router::new()
        .route("/health", get(health))
        .nest("/api", api)
        .nest_service("/uploads", ServeDir::new(state.upload_dir.clone()))
        // Ordem (de dentro pra fora): body limit -> governor global -> trace -> cors.
        // CORS fica na borda pra que respostas 429/erro também levem os headers e o
        // preflight OPTIONS não conte no rate limit.
        .layer(RequestBodyLimitLayer::new(25 * 1024 * 1024))
        .layer(GovernorLayer::new(global_governor))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::very_permissive());

    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("reaper-api listening on http://{addr}");
    // connect_info: o SmartIpKeyExtractor precisa do peer IP como fallback quando
    // não há header de proxy.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
