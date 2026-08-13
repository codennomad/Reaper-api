use axum::{extract::State, Json};
use serde::Deserialize;

use crate::auth::Admin;
use crate::config::AppState;
use crate::error::AppError;
use crate::models::Profile;

pub async fn get(State(state): State<AppState>) -> Result<Json<Profile>, AppError> {
    let profile: Profile = sqlx::query_as::<_, Profile>("SELECT * FROM profile WHERE id = 1")
        .fetch_one(&state.db)
        .await?;
    Ok(Json(profile))
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfile {
    pub handle: Option<String>,
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub location: Option<String>,
    pub birth: Option<String>,
}

pub async fn update(
    State(state): State<AppState>,
    _admin: Admin,
    Json(p): Json<UpdateProfile>,
) -> Result<Json<Profile>, AppError> {
    // COALESCE keeps the existing value when a field is omitted (NULL).
    let profile: Profile = sqlx::query_as::<_, Profile>(
        "UPDATE profile SET \
            handle       = COALESCE($1, handle), \
            display_name = COALESCE($2, display_name), \
            bio          = COALESCE($3, bio), \
            avatar_url   = COALESCE($4, avatar_url), \
            banner_url   = COALESCE($5, banner_url), \
            location     = COALESCE($6, location), \
            birth        = COALESCE($7, birth) \
         WHERE id = 1 RETURNING *",
    )
    .bind(p.handle)
    .bind(p.display_name)
    .bind(p.bio)
    .bind(p.avatar_url)
    .bind(p.banner_url)
    .bind(p.location)
    .bind(p.birth)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(profile))
}
