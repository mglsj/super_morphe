//! App icons for the web pages: Google Play's, else APKPure's, fetched once
//! and kept, else the one in the app's newest build.

use anyhow::Context;
use tokio::sync::Semaphore;

use crate::{
    AppState, apps,
    error::{ApiError, ApiResult},
    stores::Store,
};

const DAY: i64 = 24 * 60 * 60;
/// Apps rarely change their icon.
const KEEP: i64 = 30 * DAY;
/// A store may get the app later.
const RETRY_MISSING: i64 = DAY;
const RETRY_FAILED: i64 = 10 * 60;

/// The add-app list asks for dozens at once, and each takes a large page.
static FETCHES: Semaphore = Semaphore::const_new(3);

pub struct Icon {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    /// Seconds a browser may keep it.
    pub max_age: u32,
}

/// The picture's type by its first bytes; `None` for anything else.
pub(crate) fn content_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Whether the public downloads page lists `package`. Visitors get only
/// those icons, so they can't make the server look up apps of their choice.
pub async fn is_public(state: &AppState, package: &str) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM app a JOIN profile p ON p.app_id = a.id JOIN build b ON b.profile_id = p.id
         WHERE a.package_name = ? AND p.enabled = 1 AND b.status = 'succeeded' AND b.artifact_key IS NOT NULL)",
    )
    .bind(package)
    .fetch_one(&state.db)
    .await?)
}

pub async fn get(state: &AppState, package: &str) -> ApiResult<Icon> {
    if !apps::valid_package_name(package) {
        return Err(ApiError::NotFound);
    }
    let mut kept = load(state, package).await?;
    match &kept {
        // Show the old one now; the next visit gets the new one.
        Kept::Stale(_) => {
            let (state, package) = (state.clone(), package.to_owned());
            tokio::spawn(async move {
                if let Err(e) = fetch(&state, &package).await {
                    tracing::warn!(error=?e, package, "could not refresh an app icon");
                }
            });
        }
        Kept::Unknown => {
            fetch(state, package).await?;
            kept = load(state, package).await?;
        }
        Kept::Fresh(_) | Kept::Missing => {}
    }
    if let Kept::Fresh(bytes) | Kept::Stale(bytes) = kept
        && let Some(content_type) = content_type(&bytes)
    {
        return Ok(Icon {
            bytes,
            content_type,
            max_age: DAY as u32,
        });
    }
    from_build(state, package).await
}

enum Kept {
    Fresh(Vec<u8>),
    Stale(Vec<u8>),
    /// The stores had none, or couldn't be reached just now.
    Missing,
    Unknown,
}

async fn load(state: &AppState, package: &str) -> ApiResult<Kept> {
    let row: Option<(Option<String>, bool)> =
        sqlx::query_as("SELECT file_key, check_at <= unixepoch() FROM store_icon WHERE package_name = ?")
            .bind(package)
            .fetch_optional(&state.db)
            .await?;
    Ok(match row {
        Some((Some(key), due)) => match state.storage.get_bytes(&key).await {
            Ok(bytes) if due => Kept::Stale(bytes),
            Ok(bytes) => Kept::Fresh(bytes),
            Err(e) => {
                tracing::warn!(error=?e, package, "a stored app icon can't be read");
                Kept::Unknown
            }
        },
        Some((None, false)) => Kept::Missing,
        _ => Kept::Unknown,
    })
}

/// Google Play's icon, or for apps it doesn't have, APKPure's.
async fn from_stores(state: &AppState, package: &str) -> anyhow::Result<Option<Vec<u8>>> {
    for store in [Store::Play, Store::Apkpure] {
        let icon = state.services.stores.icon(store, package).await;
        let icon = icon.with_context(|| format!("asking {} for the icon", store.label()))?;
        if let Some(bytes) = icon.filter(|bytes| content_type(bytes).is_some()) {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

/// Asks the stores and records the answer; a failure keeps what there was.
async fn fetch(state: &AppState, package: &str) -> ApiResult<()> {
    let _slot = FETCHES.acquire().await.map_err(anyhow::Error::from)?;
    // Another request may have done it while this one waited.
    if matches!(load(state, package).await?, Kept::Fresh(_) | Kept::Missing) {
        return Ok(());
    }
    let (key, wait) = match from_stores(state, package).await {
        Ok(Some(bytes)) => {
            let key = format!("icons/{package}");
            state.storage.put_bytes(&key, bytes).await?;
            (Some(key), KEEP)
        }
        Ok(None) => (None, RETRY_MISSING),
        Err(e) => {
            tracing::warn!(error=?e, package, "could not get an app icon");
            (None, RETRY_FAILED)
        }
    };
    sqlx::query(
        "INSERT INTO store_icon (package_name, file_key, check_at) VALUES (?, ?, unixepoch() + ?)
         ON CONFLICT(package_name) DO UPDATE SET
             file_key = coalesce(excluded.file_key, file_key), check_at = excluded.check_at",
    )
    .bind(package)
    .bind(key)
    .bind(wait)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn from_build(state: &AppState, package: &str) -> ApiResult<Icon> {
    let key: Option<String> = sqlx::query_scalar(
        "SELECT b.icon_key FROM build b JOIN profile p ON p.id = b.profile_id JOIN app a ON a.id = p.app_id
         WHERE a.package_name = ? AND b.icon_key IS NOT NULL ORDER BY b.id DESC LIMIT 1",
    )
    .bind(package)
    .fetch_optional(&state.db)
    .await?;
    let key = key.ok_or(ApiError::NotFound)?;
    let bytes = state.storage.get_bytes(&key).await?;
    Ok(Icon {
        content_type: if key.ends_with(".webp") {
            "image/webp"
        } else {
            "image/png"
        },
        bytes,
        // A newer build may bring a new icon.
        max_age: 300,
    })
}
