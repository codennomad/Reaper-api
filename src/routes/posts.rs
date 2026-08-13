use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::Admin;
use crate::config::AppState;
use crate::error::AppError;
use crate::models::{Media, Post, PostOut};

use super::extract_hashtags;

#[derive(Debug, Deserialize)]
pub struct Pagination {
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}
fn default_limit() -> i64 {
    20
}

#[derive(Debug, Deserialize)]
pub struct CreatePost {
    pub body: String,
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub media_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct CountOut {
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct ThreadOut {
    pub ancestors: Vec<PostOut>,
    pub post: PostOut,
    pub replies: Vec<PostOut>,
}

// ── helpers ────────────────────────────────────────────────────────────────

/// Attach each post's media (one batched query, no N+1).
async fn attach_media(state: &AppState, posts: Vec<Post>) -> Result<Vec<PostOut>, AppError> {
    if posts.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = posts.iter().map(|p| p.id).collect();
    let media: Vec<Media> =
        sqlx::query_as::<_, Media>("SELECT * FROM media WHERE post_id = ANY($1) ORDER BY created_at ASC")
            .bind(&ids)
            .fetch_all(&state.db)
            .await?;

    let mut by_post: HashMap<Uuid, Vec<Media>> = HashMap::new();
    for m in media {
        if let Some(pid) = m.post_id {
            by_post.entry(pid).or_default().push(m);
        }
    }

    Ok(posts
        .into_iter()
        .map(|p| {
            let media = by_post.remove(&p.id).unwrap_or_default();
            PostOut { post: p, media, hashtags: Vec::new() }
        })
        .collect())
}

async fn load_one(state: &AppState, id: Uuid) -> Result<PostOut, AppError> {
    let post: Post = sqlx::query_as::<_, Post>("SELECT * FROM posts WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;

    let mut out = attach_media(state, vec![post]).await?.pop().unwrap();
    out.hashtags = sqlx::query_scalar::<_, String>(
        "SELECT h.tag FROM hashtags h \
         JOIN post_hashtags ph ON ph.hashtag_id = h.id \
         WHERE ph.post_id = $1 ORDER BY h.tag",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(out)
}

// ── public reads ───────────────────────────────────────────────────────────

/// Timeline: top-level posts (no parent), pinned first, newest next.
pub async fn list(
    State(state): State<AppState>,
    Query(p): Query<Pagination>,
) -> Result<Json<Vec<PostOut>>, AppError> {
    let limit = p.limit.clamp(1, 100);
    let posts: Vec<Post> = sqlx::query_as::<_, Post>(
        "SELECT * FROM posts WHERE parent_id IS NULL \
         ORDER BY pinned DESC, created_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(p.offset.max(0))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(attach_media(&state, posts).await?))
}

pub async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<PostOut>, AppError> {
    // A view counts each time the standalone post is opened.
    sqlx::query("UPDATE posts SET view_count = view_count + 1 WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(load_one(&state, id).await?))
}

pub async fn thread(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ThreadOut>, AppError> {
    let post = load_one(&state, id).await?;

    // Walk up the parent chain to build ancestors (oldest first).
    let mut ancestors: Vec<PostOut> = Vec::new();
    let mut cursor = post.post.parent_id;
    while let Some(pid) = cursor {
        let parent: Post = sqlx::query_as::<_, Post>("SELECT * FROM posts WHERE id = $1")
            .bind(pid)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?;
        cursor = parent.parent_id;
        ancestors.push(attach_media(&state, vec![parent]).await?.pop().unwrap());
    }
    ancestors.reverse();

    let reply_rows: Vec<Post> =
        sqlx::query_as::<_, Post>("SELECT * FROM posts WHERE parent_id = $1 ORDER BY created_at ASC")
            .bind(id)
            .fetch_all(&state.db)
            .await?;
    let replies = attach_media(&state, reply_rows).await?;

    Ok(Json(ThreadOut { ancestors, post, replies }))
}

pub async fn by_hashtag(
    State(state): State<AppState>,
    Path(tag): Path<String>,
    Query(p): Query<Pagination>,
) -> Result<Json<Vec<PostOut>>, AppError> {
    let limit = p.limit.clamp(1, 100);
    let posts: Vec<Post> = sqlx::query_as::<_, Post>(
        "SELECT po.* FROM posts po \
         JOIN post_hashtags ph ON ph.post_id = po.id \
         JOIN hashtags h ON h.id = ph.hashtag_id \
         WHERE h.tag = $1 ORDER BY po.created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(tag.to_lowercase())
    .bind(limit)
    .bind(p.offset.max(0))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(attach_media(&state, posts).await?))
}

// ── anonymous engagement (client dedups via localStorage) ──────────────────

pub async fn like(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<CountOut>, AppError> {
    bump(&state, id, "like_count").await
}

pub async fn repost(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<CountOut>, AppError> {
    bump(&state, id, "repost_count").await
}

pub async fn view(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<CountOut>, AppError> {
    bump(&state, id, "view_count").await
}

async fn bump(state: &AppState, id: Uuid, col: &str) -> Result<Json<CountOut>, AppError> {
    // `col` is never user input — only the three literals above.
    let sql = format!("UPDATE posts SET {col} = {col} + 1 WHERE id = $1 RETURNING {col}");
    let count: i64 = sqlx::query_scalar::<_, i64>(&sql)
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(CountOut { count }))
}

// ── admin writes ───────────────────────────────────────────────────────────

pub async fn create(
    State(state): State<AppState>,
    _admin: Admin,
    Json(input): Json<CreatePost>,
) -> Result<Json<PostOut>, AppError> {
    let body = input.body.trim().to_string();
    if body.is_empty() && input.media_ids.is_empty() {
        return Err(AppError::BadRequest("post is empty".into()));
    }
    if body.chars().count() > 4000 {
        return Err(AppError::BadRequest("post too long (max 4000)".into()));
    }

    let mut tx = state.db.begin().await?;
    let id = Uuid::new_v4();

    sqlx::query("INSERT INTO posts (id, parent_id, body) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(input.parent_id)
        .bind(&body)
        .execute(&mut *tx)
        .await?;

    if let Some(parent) = input.parent_id {
        sqlx::query("UPDATE posts SET reply_count = reply_count + 1 WHERE id = $1")
            .bind(parent)
            .execute(&mut *tx)
            .await?;
    }

    if !input.media_ids.is_empty() {
        sqlx::query("UPDATE media SET post_id = $1 WHERE id = ANY($2) AND post_id IS NULL")
            .bind(id)
            .bind(&input.media_ids)
            .execute(&mut *tx)
            .await?;
    }

    for tag in extract_hashtags(&body) {
        let hid: i64 = sqlx::query_scalar::<_, i64>(
            "INSERT INTO hashtags (tag) VALUES ($1) \
             ON CONFLICT (tag) DO UPDATE SET tag = EXCLUDED.tag RETURNING id",
        )
        .bind(&tag)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO post_hashtags (post_id, hashtag_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(hid)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(Json(load_one(&state, id).await?))
}

pub async fn delete(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<Uuid>,
) -> Result<Json<CountOut>, AppError> {
    // Decrement the parent's reply_count if this was a reply.
    let parent: Option<Uuid> =
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT parent_id FROM posts WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .flatten();

    let res = sqlx::query("DELETE FROM posts WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    if let Some(pid) = parent {
        sqlx::query("UPDATE posts SET reply_count = GREATEST(reply_count - 1, 0) WHERE id = $1")
            .bind(pid)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(CountOut { count: res.rows_affected() as i64 }))
}

#[derive(Debug, Deserialize)]
pub struct PinInput {
    pub pinned: bool,
}

pub async fn set_pin(
    State(state): State<AppState>,
    _admin: Admin,
    Path(id): Path<Uuid>,
    Json(input): Json<PinInput>,
) -> Result<Json<PostOut>, AppError> {
    if input.pinned {
        // Only one pinned post at a time.
        sqlx::query("UPDATE posts SET pinned = FALSE WHERE pinned = TRUE")
            .execute(&state.db)
            .await?;
    }
    let res = sqlx::query("UPDATE posts SET pinned = $1 WHERE id = $2")
        .bind(input.pinned)
        .bind(id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(Json(load_one(&state, id).await?))
}
