use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Post {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub body: String,
    pub pinned: bool,
    pub view_count: i64,
    pub like_count: i64,
    pub repost_count: i64,
    pub reply_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Media {
    pub id: Uuid,
    pub post_id: Option<Uuid>,
    pub url: String,
    pub mime: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub alt: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Profile {
    pub id: i32,
    pub handle: String,
    pub display_name: String,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub location: Option<String>,
    pub birth: Option<String>,
    pub joined_at: DateTime<Utc>,
}

/// A post enriched with its media + hashtags for the API response.
#[derive(Debug, Serialize)]
pub struct PostOut {
    #[serde(flatten)]
    pub post: Post,
    pub media: Vec<Media>,
    pub hashtags: Vec<String>,
}
