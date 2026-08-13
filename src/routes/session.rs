use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};

use crate::auth::{issue_token, pin_matches, Admin};
use crate::config::AppState;
use crate::error::AppError;

#[derive(Debug, Deserialize)]
pub struct LoginInput {
    pub pin: String,
}

#[derive(Debug, Serialize)]
pub struct TokenOut {
    pub token: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> Result<Json<TokenOut>, AppError> {
    if !pin_matches(&input.pin, &state.admin_pin) {
        return Err(AppError::Unauthorized);
    }
    let token = issue_token(&state.jwt_secret, state.jwt_expires_days)?;
    Ok(Json(TokenOut { token }))
}

#[derive(Debug, Serialize)]
pub struct MeOut {
    pub admin: bool,
}

/// Succeeds only if the `Admin` extractor validated the bearer token.
pub async fn me(_admin: Admin) -> Json<MeOut> {
    Json(MeOut { admin: true })
}
