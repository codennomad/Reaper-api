use std::io::Cursor;

use axum::{
    extract::{Multipart, State},
    Json,
};
use image::{GenericImageView, ImageFormat};
use uuid::Uuid;

use crate::auth::Admin;
use crate::config::AppState;
use crate::error::AppError;
use crate::models::Media;

/// Re-encoded image ready to persist. Re-encoding drops all EXIF/metadata.
struct Processed {
    bytes: Vec<u8>,
    mime: &'static str,
    ext: &'static str,
    width: i32,
    height: i32,
}

fn process_image(data: &[u8]) -> Result<Processed, AppError> {
    let fmt = image::guess_format(data)
        .map_err(|_| AppError::BadRequest("unrecognized image format".into()))?;

    // GIFs pass through untouched (no EXIF to strip, and re-encoding kills animation).
    if fmt == ImageFormat::Gif {
        let (w, h) = image::load_from_memory(data)
            .map(|i| i.dimensions())
            .unwrap_or((0, 0));
        return Ok(Processed {
            bytes: data.to_vec(),
            mime: "image/gif",
            ext: "gif",
            width: w as i32,
            height: h as i32,
        });
    }

    // Everything else: decode + re-encode to strip metadata (EXIF geolocation, etc).
    let img = image::load_from_memory(data)
        .map_err(|e| AppError::BadRequest(format!("invalid image: {e}")))?;
    let (w, h) = img.dimensions();
    let mut buf = Vec::new();

    let (mime, ext) = match fmt {
        ImageFormat::Jpeg => {
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Jpeg)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ("image/jpeg", "jpg")
        }
        ImageFormat::Png => {
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ("image/png", "png")
        }
        // WebP (and anything else decodable) is normalized to PNG on the way out.
        _ => {
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            ("image/png", "png")
        }
    };

    Ok(Processed { bytes: buf, mime, ext, width: w as i32, height: h as i32 })
}

pub async fn upload(
    State(state): State<AppState>,
    _admin: Admin,
    mut multipart: Multipart,
) -> Result<Json<Media>, AppError> {
    let mut alt: Option<String> = None;
    let mut file: Option<Vec<u8>> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        match field.name() {
            Some("alt") => {
                alt = field.text().await.ok().filter(|s| !s.is_empty());
            }
            Some("file") => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                file = Some(bytes.to_vec());
            }
            _ => {}
        }
    }

    let data = file.ok_or_else(|| AppError::BadRequest("missing 'file' field".into()))?;
    let processed = process_image(&data)?;

    let id = Uuid::new_v4();
    let filename = format!("{id}.{}", processed.ext);
    let path = std::path::Path::new(&state.upload_dir).join(&filename);
    tokio::fs::write(&path, &processed.bytes)
        .await
        .map_err(|e| AppError::Internal(format!("write failed: {e}")))?;

    let url = format!("/uploads/{filename}");
    let media: Media = sqlx::query_as::<_, Media>(
        "INSERT INTO media (id, post_id, url, mime, width, height, alt) \
         VALUES ($1, NULL, $2, $3, $4, $5, $6) RETURNING *",
    )
    .bind(id)
    .bind(&url)
    .bind(processed.mime)
    .bind(processed.width)
    .bind(processed.height)
    .bind(alt)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(media))
}
