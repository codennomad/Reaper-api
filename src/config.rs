use sqlx::PgPool;

/// Shared application state (wrapped in `Arc` — see `AppState`).
pub struct Inner {
    pub db: PgPool,
    pub jwt_secret: String,
    pub admin_pin: String,
    pub jwt_expires_days: i64,
    pub upload_dir: String,
}

pub type AppState = std::sync::Arc<Inner>;
