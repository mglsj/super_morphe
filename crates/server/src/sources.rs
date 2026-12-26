//! Patch sources: GitHub repos that publish Morphe `.mpp` bundles.
//!
//! Each source is pinned to one release. Refreshing records the newest
//! release and, the first time, pins and downloads it. Moving to a newer
//! release is a separate, explicit step (`apply_update`).

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use anyhow::Context;
use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use ts_rs::TS;

use crate::{
    AppState,
    error::{ApiError, ApiResult},
    github::{Release, RepoInfo, RepoRef, pick_release},
    metadata::{BundleManifest, BundleMetadata, PackageSummary, PatchInfo, compare_versions, package_summaries},
};

pub const BUNDLE_SUFFIX: &str = ".mpp";

type Result<T> = ApiResult<T>;

#[derive(Debug, Clone, FromRow)]
struct SourceRow {
    id: i64,
    name: String,
    repo: String,
    official: bool,
    prerelease: bool,
    enabled: bool,
    pinned_signer: Option<String>,
    pinned_tag: Option<String>,
    latest_tag: Option<String>,
    last_checked_at: Option<i64>,
    last_error: Option<String>,
    description: Option<String>,
    stars: Option<i64>,
    archived: bool,
    missing: bool,
    pushed_at: Option<i64>,
    released_at: Option<i64>,
    include_new_apps: bool,
}

/// Days without an update after which a source may be abandoned.
const INACTIVE_DAYS: i64 = 30;

/// Why a source may no longer be maintained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SourceWarning {
    /// GitHub has no such repository: deleted or made private.
    Deleted,
    /// Read-only on GitHub.
    Archived,
    /// No push and no release for more than 30 days.
    Inactive,
}

impl SourceRow {
    fn last_activity(&self) -> Option<i64> {
        self.pushed_at.max(self.released_at)
    }

    fn warning(&self, now: i64) -> Option<SourceWarning> {
        if self.missing {
            Some(SourceWarning::Deleted)
        } else if self.archived {
            Some(SourceWarning::Archived)
        } else if self.last_activity().is_some_and(|t| now - t > INACTIVE_DAYS * 86400) {
            Some(SourceWarning::Inactive)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, FromRow)]
struct BundleRow {
    tag: String,
    version: String,
    signer: Option<String>,
    size: i64,
    fetched_at: i64,
    metadata: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SourceView {
    pub id: i64,
    pub name: String,
    pub repo: String,
    pub official: bool,
    pub prerelease: bool,
    pub enabled: bool,
    pub pinned_signer: Option<String>,
    pub pinned_tag: Option<String>,
    pub latest_tag: Option<String>,
    pub update_available: bool,
    pub last_checked_at: Option<i64>,
    pub last_error: Option<String>,
    /// The repository's description on GitHub.
    pub description: Option<String>,
    pub stars: Option<i64>,
    /// The newest push or release.
    pub last_activity_at: Option<i64>,
    /// Set when the source may be abandoned.
    pub warning: Option<SourceWarning>,
    /// Apps the bundle has patches for, and how many of them are used.
    pub app_count: usize,
    pub used_app_count: usize,
    /// The bundle for `pinned_tag`, once downloaded.
    pub bundle: Option<BundleSummary>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BundleSummary {
    pub tag: String,
    pub version: String,
    pub signer: Option<String>,
    pub patch_count: usize,
    pub size: i64,
    pub fetched_at: i64,
}

/// Everything the patch browser shows for a source's pinned bundle.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BundleView {
    pub source: SourceView,
    pub manifest: Option<BundleManifest>,
    pub packages: Vec<PackageSummary>,
    pub patches: Vec<PatchInfo>,
}

/// `SELECT <source columns> FROM patch_source <rest>` as a literal SQL string.
macro_rules! select_sources {
    ($rest:literal) => {
        concat!(
            "SELECT id, name, repo, official, prerelease, enabled, pinned_signer, pinned_tag, latest_tag, ",
            "last_checked_at, last_error, description, stars, archived, missing, pushed_at, released_at, ",
            "include_new_apps FROM patch_source ",
            $rest
        )
    };
}

async fn load_source(db: &SqlitePool, id: i64) -> Result<SourceRow> {
    sqlx::query_as(select_sources!("WHERE id = ?"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(ApiError::NotFound)
}

async fn load_bundle(db: &SqlitePool, source_id: i64, tag: &str) -> Result<Option<BundleRow>> {
    Ok(sqlx::query_as(
        "SELECT tag, version, signer, size, fetched_at, metadata FROM bundle WHERE source_id = ? AND tag = ?",
    )
    .bind(source_id)
    .bind(tag)
    .fetch_optional(db)
    .await?)
}

fn parse_metadata(row: &BundleRow) -> Result<BundleMetadata> {
    Ok(serde_json::from_str(&row.metadata).context("stored bundle metadata is unreadable")?)
}

/// The admin's choice of a source's apps.
#[derive(Debug, Clone, Default)]
pub struct AppChoice {
    chosen: HashMap<String, bool>,
    include_new: bool,
}

impl AppChoice {
    pub fn uses(&self, package: &str) -> bool {
        self.chosen.get(package).copied().unwrap_or(self.include_new)
    }
}

/// Every source's choice, by source id.
async fn app_choices(db: &SqlitePool) -> Result<HashMap<i64, AppChoice>> {
    let mut out: HashMap<i64, AppChoice> =
        sqlx::query_as::<_, (i64, bool)>("SELECT id, include_new_apps FROM patch_source")
            .fetch_all(db)
            .await?
            .into_iter()
            .map(|(id, include_new)| {
                (
                    id,
                    AppChoice {
                        include_new,
                        ..Default::default()
                    },
                )
            })
            .collect();
    let rows: Vec<(i64, String, bool)> = sqlx::query_as("SELECT source_id, package_name, used FROM source_app")
        .fetch_all(db)
        .await?;
    for (id, package, used) in rows {
        if let Some(c) = out.get_mut(&id) {
            c.chosen.insert(package, used);
        }
    }
    Ok(out)
}

/// Packages the patches name.
fn packages(patches: &[PatchInfo]) -> HashSet<&str> {
    patches
        .iter()
        .flat_map(|p| p.compatible_packages.iter().flatten())
        .filter_map(|c| c.package_name.as_deref())
        .collect()
}

async fn view(db: &SqlitePool, s: SourceRow) -> Result<SourceView> {
    let bundle = match &s.pinned_tag {
        Some(tag) => load_bundle(db, s.id, tag).await?,
        None => None,
    };
    let (mut app_count, mut used_app_count) = (0, 0);
    let bundle = match bundle {
        Some(b) => {
            let meta = parse_metadata(&b)?;
            let choice = app_choices(db).await?.remove(&s.id).unwrap_or_default();
            let apps = packages(&meta.patches);
            app_count = apps.len();
            used_app_count = apps.iter().filter(|p| choice.uses(p)).count();
            Some(BundleSummary {
                patch_count: meta.patches.len(),
                tag: b.tag,
                version: b.version,
                signer: b.signer,
                size: b.size,
                fetched_at: b.fetched_at,
            })
        }
        None => None,
    };
    let now: i64 = sqlx::query_scalar("SELECT unixepoch()").fetch_one(db).await?;
    Ok(SourceView {
        update_available: match (&s.latest_tag, &s.pinned_tag) {
            (Some(latest), Some(pinned)) => compare_tags(latest, pinned) == Ordering::Greater,
            _ => false,
        },
        last_activity_at: s.last_activity(),
        warning: s.warning(now),
        id: s.id,
        name: s.name,
        repo: s.repo,
        official: s.official,
        prerelease: s.prerelease,
        enabled: s.enabled,
        pinned_signer: s.pinned_signer,
        pinned_tag: s.pinned_tag,
        latest_tag: s.latest_tag,
        last_checked_at: s.last_checked_at,
        last_error: s.last_error,
        description: s.description,
        stars: s.stars,
        app_count,
        used_app_count,
        bundle,
    })
}

pub async fn list(db: &SqlitePool) -> Result<Vec<SourceView>> {
    let rows: Vec<SourceRow> = sqlx::query_as(select_sources!("ORDER BY official DESC, name COLLATE NOCASE"))
        .fetch_all(db)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(view(db, row).await?);
    }
    Ok(out)
}

pub async fn get(db: &SqlitePool, id: i64) -> Result<SourceView> {
    view(db, load_source(db, id).await?).await
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::BadRequest("name must be 1-100 characters".into()));
    }
    Ok(name.to_string())
}

pub async fn create(db: &SqlitePool, repo: &str, name: Option<&str>, prerelease: bool) -> Result<SourceView> {
    let repo = RepoRef::parse(repo)
        .ok_or_else(|| ApiError::BadRequest("enter a GitHub repository as owner/name or its URL".into()))?;
    let name = match name.filter(|n| !n.trim().is_empty()) {
        Some(n) => clean_name(n)?,
        None => repo.name.clone(),
    };
    let res = sqlx::query(
        "INSERT INTO patch_source (name, repo, prerelease, created_at) VALUES (?, ?, ?, unixepoch())
         ON CONFLICT(repo) DO NOTHING",
    )
    .bind(&name)
    .bind(repo.to_string())
    .bind(prerelease)
    .execute(db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::Conflict("that repository is already a patch source"));
    }
    get(db, res.last_insert_rowid()).await
}

#[derive(Debug, Default, serde::Deserialize, TS)]
#[ts(export)]
pub struct SourceUpdate {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub prerelease: Option<bool>,
    #[ts(optional)]
    pub enabled: Option<bool>,
}

pub async fn update(db: &SqlitePool, id: i64, u: SourceUpdate) -> Result<SourceView> {
    let s = load_source(db, id).await?;
    let name = match u.name.as_deref() {
        Some(n) => clean_name(n)?,
        None => s.name,
    };
    sqlx::query("UPDATE patch_source SET name = ?, prerelease = ?, enabled = ? WHERE id = ?")
        .bind(name)
        .bind(u.prerelease.unwrap_or(s.prerelease))
        .bind(u.enabled.unwrap_or(s.enabled))
        .bind(id)
        .execute(db)
        .await?;
    get(db, id).await
}

pub async fn delete(state: &AppState, id: i64) -> Result<()> {
    let _guard = state.sources_lock.lock().await;
    let s = load_source(&state.db, id).await?;
    if s.official {
        return Err(ApiError::Conflict(
            "the official Morphe source can be disabled but not deleted",
        ));
    }
    let keys: Vec<(String,)> = sqlx::query_as("SELECT file_key FROM bundle WHERE source_id = ?")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    sqlx::query("DELETE FROM patch_source WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    for (key,) in keys {
        if let Err(e) = state.storage.delete(&key).await {
            tracing::warn!(error = ?e, key, "could not delete bundle file");
        }
    }
    Ok(())
}

/// What to do about a bundle's signer, given the source's pinned signer.
#[derive(Debug, PartialEq, Eq)]
pub enum SignerCheck {
    /// Signed by the pinned key.
    Trusted,
    /// No key pinned yet: pin this one.
    PinNew(String),
    /// No key pinned and the bundle is unsigned.
    Unsigned,
}

pub fn check_signer(pinned: Option<&str>, meta: &BundleMetadata) -> std::result::Result<SignerCheck, String> {
    if let Some(err) = &meta.signature_error {
        return Err(format!("the patches' signature is invalid: {err}"));
    }
    match (pinned, meta.signer.as_deref()) {
        (Some(p), Some(s)) if p == s => Ok(SignerCheck::Trusted),
        (Some(_), Some(s)) => Err(format!(
            "the patches are signed by an unexpected key ({s}); refusing to use them"
        )),
        (Some(_), None) => Err("the patches are unsigned but this source requires a signature".into()),
        (None, Some(s)) => Ok(SignerCheck::PinNew(s.to_string())),
        (None, None) => Ok(SignerCheck::Unsigned),
    }
}

/// Checks GitHub for the newest release, pins it if nothing is pinned yet,
/// and makes sure the pinned bundle is downloaded. Errors are recorded on
/// the source as `last_error`.
pub async fn refresh(state: &AppState, id: i64) -> Result<SourceView> {
    with_recorded_outcome(state, id, |s| async move { sync_with_github(state, &s).await }).await
}

/// Moves the pin to the newest release seen by the last refresh and
/// downloads it. The old pin stays if the new bundle is rejected.
pub async fn apply_update(state: &AppState, id: i64) -> Result<SourceView> {
    with_recorded_outcome(state, id, |s| async move {
        let latest = s
            .latest_tag
            .clone()
            .ok_or_else(|| ApiError::BadRequest("refresh the source first".into()))?;
        let release = state
            .services
            .github
            .release_by_tag(&s.repo, &latest)
            .await
            .map_err(upstream)?;
        ensure_bundle(state, &s, &release).await?;
        pin_tag(&state.db, s.id, &latest).await
    })
    .await
}

/// Runs `work` on the source while holding the sources lock, records its
/// result as `last_error`/`last_checked_at`, and returns the updated view.
async fn with_recorded_outcome<F, Fut>(state: &AppState, id: i64, work: F) -> Result<SourceView>
where
    F: FnOnce(SourceRow) -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let _guard = state.sources_lock.lock().await;
    let source = load_source(&state.db, id).await?;
    let outcome = work(source).await;
    record_outcome(&state.db, id, &outcome).await?;
    outcome?;
    get(&state.db, id).await
}

async fn pin_tag(db: &SqlitePool, id: i64, tag: &str) -> Result<()> {
    sqlx::query("UPDATE patch_source SET pinned_tag = ? WHERE id = ?")
        .bind(tag)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

async fn record_outcome(db: &SqlitePool, id: i64, outcome: &Result<()>) -> Result<()> {
    let error = outcome.as_ref().err().map(|e| e.to_string());
    sqlx::query("UPDATE patch_source SET last_error = ?, last_checked_at = unixepoch() WHERE id = ?")
        .bind(error)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

fn upstream(e: anyhow::Error) -> ApiError {
    ApiError::Upstream(format!("{e:#}"))
}

/// Records what GitHub says about the repository. Fails only if it is gone:
/// when GitHub can't be asked, what is known stays.
async fn record_repo(state: &AppState, s: &SourceRow, found: anyhow::Result<Option<RepoInfo>>) -> Result<()> {
    let info = match found {
        Ok(info) => info,
        Err(e) => {
            tracing::warn!(error = ?e, repo = %s.repo, "could not read the repository's details");
            return Ok(());
        }
    };
    let Some(info) = info else {
        sqlx::query("UPDATE patch_source SET missing = 1 WHERE id = ?")
            .bind(s.id)
            .execute(&state.db)
            .await?;
        return Err(ApiError::Upstream(format!(
            "GitHub has no repository {}: it was deleted or made private, or the name is wrong",
            s.repo
        )));
    };
    sqlx::query(
        "UPDATE patch_source SET missing = 0, description = ?, stars = ?, archived = ?, pushed_at = unixepoch(?)
         WHERE id = ?",
    )
    .bind(info.description.filter(|d| !d.trim().is_empty()))
    .bind(info.stars)
    .bind(info.archived)
    .bind(info.pushed_at)
    .bind(s.id)
    .execute(&state.db)
    .await?;
    Ok(())
}

async fn sync_with_github(state: &AppState, s: &SourceRow) -> Result<()> {
    let github = &state.services.github;
    let (repo, releases) = tokio::join!(github.repo(&s.repo), github.releases(&s.repo));
    record_repo(state, s, repo).await?;
    let releases = releases.map_err(upstream)?;
    let (latest, _) = pick_release(&releases, s.prerelease, BUNDLE_SUFFIX).ok_or_else(|| {
        ApiError::Upstream(format!(
            "{} has no {}release with a {BUNDLE_SUFFIX} file",
            s.repo,
            if s.prerelease { "" } else { "stable " }
        ))
    })?;
    sqlx::query("UPDATE patch_source SET latest_tag = ?, released_at = unixepoch(?) WHERE id = ?")
        .bind(&latest.tag_name)
        .bind(&latest.published_at)
        .bind(s.id)
        .execute(&state.db)
        .await?;

    match &s.pinned_tag {
        None => {
            ensure_bundle(state, s, latest).await?;
            pin_tag(&state.db, s.id, &latest.tag_name).await?;
        }
        Some(tag) if load_bundle(&state.db, s.id, tag).await?.is_none() => {
            let release = match releases.iter().find(|r| &r.tag_name == tag) {
                Some(r) => r.clone(),
                None => state
                    .services
                    .github
                    .release_by_tag(&s.repo, tag)
                    .await
                    .map_err(upstream)?,
            };
            ensure_bundle(state, s, &release).await?;
        }
        Some(_) => {}
    }
    Ok(())
}

/// Downloads, reads and verifies the release's bundle unless it is already
/// stored. Pins the signer on first use.
async fn ensure_bundle(state: &AppState, s: &SourceRow, release: &Release) -> Result<()> {
    if load_bundle(&state.db, s.id, &release.tag_name).await?.is_some() {
        return Ok(());
    }
    let asset = release
        .asset_ending_with(BUNDLE_SUFFIX)
        .ok_or_else(|| ApiError::Upstream(format!("release {} has no {BUNDLE_SUFFIX} file", release.tag_name)))?;

    let tmp = tempfile::Builder::new()
        .suffix(BUNDLE_SUFFIX)
        .tempfile_in(state.config.tmp_dir())
        .context("creating temp file")?;
    let downloaded = state
        .services
        .github
        .download(&asset.browser_download_url, tmp.path())
        .await
        .map_err(upstream)?;
    let meta = state.services.patch_tool.dump(tmp.path()).await.map_err(upstream)?;

    let check = check_signer(s.pinned_signer.as_deref(), &meta).map_err(ApiError::Upstream)?;
    if meta.manifest.as_ref().is_some_and(|m| m.requires_newer_patcher) {
        return Err(ApiError::Upstream(format!(
            "release {} needs a newer morphe-desktop than the one installed",
            release.tag_name
        )));
    }

    let version = meta
        .manifest
        .as_ref()
        .and_then(|m| m.version.clone())
        .unwrap_or_else(|| release.tag_name.trim_start_matches('v').to_string());
    // One file per release, so a repo reusing an asset name never overwrites a pinned bundle.
    let file_key = format!(
        "bundles/{}/{}/{}",
        s.id,
        sanitize(&release.tag_name),
        sanitize(&asset.name)
    );
    state.storage.put_file(&file_key, tmp.path()).await?;

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO bundle (source_id, tag, version, asset_name, file_key, sha256, size, signer, metadata, fetched_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, unixepoch())",
    )
    .bind(s.id)
    .bind(&release.tag_name)
    .bind(&version)
    .bind(&asset.name)
    .bind(&file_key)
    .bind(&downloaded.sha256)
    .bind(downloaded.size as i64)
    .bind(&meta.signer)
    .bind(serde_json::to_string(&meta).context("encoding metadata")?)
    .execute(&mut *tx)
    .await?;
    if let SignerCheck::PinNew(signer) = check {
        sqlx::query("UPDATE patch_source SET pinned_signer = ? WHERE id = ?")
            .bind(signer)
            .bind(s.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    tracing::info!(repo = %s.repo, tag = %release.tag_name, "stored patch bundle");
    Ok(())
}

/// Orders release tags like `v2.6.0-dev.11`: numeric core first, and a
/// pre-release sorts before the plain release with the same core.
pub fn compare_tags(a: &str, b: &str) -> Ordering {
    let split = |t: &str| {
        let t = t.strip_prefix('v').unwrap_or(t);
        match t.split_once('-') {
            Some((core, pre)) => (core.to_string(), Some(pre.to_string())),
            None => (t.to_string(), None),
        }
    };
    let ((ca, pa), (cb, pb)) = (split(a), split(b));
    compare_versions(&ca, &cb).then_with(|| match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => compare_versions(&x, &y),
    })
}

/// Keeps a file name safe to use as a storage key segment.
fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A source together with its pinned, downloaded bundle.
#[derive(Clone)]
pub struct PinnedBundle {
    pub source_id: i64,
    pub source_name: String,
    pub enabled: bool,
    pub tag: String,
    pub version: String,
    pub sha256: String,
    /// Where the .mpp file is stored.
    pub file_key: String,
    pub repo: String,
    pub meta: Arc<BundleMetadata>,
    pub apps: AppChoice,
}

impl PinnedBundle {
    /// Whether the source's patches may be used for the app: not when the
    /// admin left the app out. Apps the bundle doesn't name can always use
    /// its universal patches.
    pub fn serves(&self, package: &str) -> bool {
        self.apps.uses(package) || !self.meta.patches.iter().any(|p| p.names(package))
    }
}

#[derive(sqlx::FromRow)]
struct PinnedRow {
    source_id: i64,
    source_name: String,
    enabled: bool,
    bundle_id: i64,
    tag: String,
    version: String,
    sha256: String,
    file_key: String,
    repo: String,
}

/// Every source that has its pinned bundle downloaded, official first.
pub async fn pinned_bundles(state: &AppState) -> Result<Vec<PinnedBundle>> {
    let rows: Vec<PinnedRow> = sqlx::query_as(
        "SELECT s.id AS source_id, s.name AS source_name, s.enabled, b.id AS bundle_id, b.tag, b.version, b.sha256,
                b.file_key, s.repo FROM patch_source s
         JOIN bundle b ON b.source_id = s.id AND b.tag = s.pinned_tag
         ORDER BY s.official DESC, s.name COLLATE NOCASE",
    )
    .fetch_all(&state.db)
    .await?;
    let mut choices = app_choices(&state.db).await?;
    // Only pinned bundles are read, so drop entries for any others.
    state
        .bundle_cache
        .lock()
        .unwrap()
        .retain(|sha, _| rows.iter().any(|r| &r.sha256 == sha));
    let mut out = Vec::with_capacity(rows.len());
    for PinnedRow {
        source_id,
        source_name,
        enabled,
        bundle_id,
        tag,
        version,
        sha256,
        file_key,
        repo,
    } in rows
    {
        let cached = state.bundle_cache.lock().unwrap().get(&sha256).cloned();
        let meta = match cached {
            Some(m) => m,
            None => {
                let (json,): (String,) = sqlx::query_as("SELECT metadata FROM bundle WHERE id = ?")
                    .bind(bundle_id)
                    .fetch_one(&state.db)
                    .await?;
                let meta: BundleMetadata =
                    serde_json::from_str(&json).context("stored bundle metadata is unreadable")?;
                let meta = Arc::new(meta);
                state.bundle_cache.lock().unwrap().insert(sha256.clone(), meta.clone());
                meta
            }
        };
        out.push(PinnedBundle {
            source_id,
            source_name,
            enabled,
            tag,
            version,
            sha256,
            file_key,
            repo,
            meta,
            apps: choices.remove(&source_id).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// The pinned bundle with per-app summaries, for the patch browser.
pub async fn bundle_view(db: &SqlitePool, id: i64) -> Result<BundleView> {
    let s = load_source(db, id).await?;
    let tag = s.pinned_tag.clone().ok_or(ApiError::NotFound)?;
    let row = load_bundle(db, id, &tag).await?.ok_or(ApiError::NotFound)?;
    let meta = parse_metadata(&row)?;
    Ok(BundleView {
        packages: package_summaries(&meta.patches),
        manifest: meta.manifest,
        patches: meta.patches,
        source: view(db, s).await?,
    })
}

/// One app a source has patches for.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SourceApp {
    pub package_name: String,
    pub name: Option<String>,
    pub icon_color: Option<String>,
    pub patch_count: usize,
    pub recommended_version: Option<String>,
    /// Chosen by the admin (or by default).
    pub used: bool,
    /// Appeared in the bundle after the admin last chose.
    pub is_new: bool,
    /// The id of the app, if it has been added to SuperMorphe.
    pub app_id: Option<i64>,
}

/// What a source is and offers, for the page shown after adding it.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SourceDetails {
    pub source: SourceView,
    pub manifest: Option<BundleManifest>,
    /// Patches that work on any app.
    pub universal_patch_count: usize,
    /// Use apps that later releases add.
    pub include_new_apps: bool,
    pub apps: Vec<SourceApp>,
}

pub async fn details(db: &SqlitePool, id: i64) -> Result<SourceDetails> {
    let s = load_source(db, id).await?;
    let include_new_apps = s.include_new_apps;
    let meta = match &s.pinned_tag {
        Some(tag) => load_bundle(db, id, tag)
            .await?
            .as_ref()
            .map(parse_metadata)
            .transpose()?,
        None => None,
    };
    let source = view(db, s).await?;
    let Some(meta) = meta else {
        return Ok(SourceDetails {
            source,
            manifest: None,
            universal_patch_count: 0,
            include_new_apps,
            apps: vec![],
        });
    };
    let choice = app_choices(db).await?.remove(&id).unwrap_or_default();
    let added: HashMap<String, i64> = sqlx::query_as("SELECT package_name, id FROM app")
        .fetch_all(db)
        .await?
        .into_iter()
        .collect();
    let apps = package_summaries(&meta.patches)
        .into_iter()
        .map(|p| SourceApp {
            used: choice.uses(&p.package_name),
            is_new: !choice.chosen.is_empty() && !choice.chosen.contains_key(&p.package_name),
            app_id: added.get(&p.package_name).copied(),
            package_name: p.package_name,
            name: p.name,
            icon_color: p.icon_color,
            patch_count: p.patch_count,
            recommended_version: p.recommended_version,
        })
        .collect();
    Ok(SourceDetails {
        source,
        universal_patch_count: meta.patches.iter().filter(|p| p.is_universal()).count(),
        manifest: meta.manifest,
        include_new_apps,
        apps,
    })
}

#[derive(Debug, serde::Deserialize, TS)]
#[ts(export)]
pub struct SourceAppsUpdate {
    /// Use apps that later releases add.
    pub include_new_apps: bool,
    /// Package names to use; the bundle's other apps are left out.
    pub used: Vec<String>,
}

/// Chooses which of the source's apps to use. Choices for apps the current
/// bundle doesn't have are kept, in case they come back.
pub async fn choose_apps(state: &AppState, id: i64, u: SourceAppsUpdate) -> Result<SourceDetails> {
    // The bundle must not change between reading its apps and saving.
    let _guard = state.sources_lock.lock().await;
    let s = load_source(&state.db, id).await?;
    let row = match &s.pinned_tag {
        Some(tag) => load_bundle(&state.db, id, tag).await?,
        None => None,
    };
    let row = row.ok_or_else(|| ApiError::BadRequest("that patch source has no downloaded patches yet".into()))?;
    let meta = parse_metadata(&row)?;
    let offered = packages(&meta.patches);
    if let Some(unknown) = u.used.iter().find(|p| !offered.contains(p.as_str())) {
        return Err(ApiError::BadRequest(format!(
            "this source has no patches for {unknown}"
        )));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE patch_source SET include_new_apps = ? WHERE id = ?")
        .bind(u.include_new_apps)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for package in &offered {
        sqlx::query(
            "INSERT INTO source_app (source_id, package_name, used) VALUES (?, ?, ?)
             ON CONFLICT (source_id, package_name) DO UPDATE SET used = excluded.used",
        )
        .bind(id)
        .bind(package)
        .bind(u.used.iter().any(|p| p == package))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    details(&state.db, id).await
}

/// A patch source as one app sees it.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SourceForApp {
    pub id: i64,
    pub name: String,
    pub repo: String,
    pub official: bool,
    /// Patches made for this app.
    pub patch_count: usize,
    /// Patches that work on any app.
    pub universal_patch_count: usize,
    pub warning: Option<SourceWarning>,
    pub last_activity_at: Option<i64>,
    /// `false` until the source's bundle is downloaded: it may still have patches.
    pub downloaded: bool,
    /// The app was left out in the source's own settings.
    pub left_out: bool,
}

/// The enabled sources, the most useful to the app first: those with patches
/// for it, then those with only universal ones, then the rest.
pub async fn for_app(state: &AppState, app_id: i64) -> Result<Vec<SourceForApp>> {
    let app = crate::apps::load(&state.db, app_id).await?;
    let bundles: HashMap<i64, PinnedBundle> = pinned_bundles(state)
        .await?
        .into_iter()
        .map(|b| (b.source_id, b))
        .collect();
    let now: i64 = sqlx::query_scalar("SELECT unixepoch()").fetch_one(&state.db).await?;
    let rows: Vec<SourceRow> = sqlx::query_as(select_sources!(
        "WHERE enabled = 1 ORDER BY official DESC, name COLLATE NOCASE"
    ))
    .fetch_all(&state.db)
    .await?;
    let mut out: Vec<SourceForApp> = rows
        .into_iter()
        .map(|s| {
            let bundle = bundles.get(&s.id);
            let patches = bundle.map_or(&[][..], |b| &b.meta.patches);
            SourceForApp {
                patch_count: patches.iter().filter(|p| p.names(&app.package_name)).count(),
                universal_patch_count: patches.iter().filter(|p| p.is_universal()).count(),
                warning: s.warning(now),
                last_activity_at: s.last_activity(),
                downloaded: bundle.is_some(),
                left_out: bundle.is_some_and(|b| !b.serves(&app.package_name)),
                id: s.id,
                name: s.name,
                repo: s.repo,
                official: s.official,
            }
        })
        .collect();
    out.sort_by_key(|s| {
        let usable = if s.left_out { 0 } else { s.patch_count };
        std::cmp::Reverse((usable, s.universal_patch_count.min(1)))
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(signer: Option<&str>, error: Option<&str>) -> BundleMetadata {
        BundleMetadata {
            schema: 1,
            signer: signer.map(Into::into),
            signature_error: error.map(Into::into),
            manifest: None,
            patches: vec![],
        }
    }

    #[test]
    fn signer_rules() {
        assert_eq!(
            check_signer(Some("k"), &meta(Some("k"), None)),
            Ok(SignerCheck::Trusted)
        );
        assert!(check_signer(Some("k"), &meta(Some("other"), None)).is_err());
        assert!(check_signer(Some("k"), &meta(None, None)).is_err());
        assert_eq!(
            check_signer(None, &meta(Some("k"), None)),
            Ok(SignerCheck::PinNew("k".into()))
        );
        assert_eq!(check_signer(None, &meta(None, None)), Ok(SignerCheck::Unsigned));
        // A broken signature is never acceptable, pinned or not.
        assert!(check_signer(None, &meta(None, Some("tampered"))).is_err());
        assert!(check_signer(Some("k"), &meta(Some("k"), Some("tampered"))).is_err());
    }

    #[test]
    fn orders_release_tags() {
        assert_eq!(compare_tags("v2.6.0-dev.11", "v2.5.0"), Ordering::Greater);
        assert_eq!(compare_tags("v2.5.0", "v2.6.0-dev.11"), Ordering::Less);
        assert_eq!(compare_tags("v2.6.0", "v2.6.0-dev.11"), Ordering::Greater);
        assert_eq!(compare_tags("v2.6.0-dev.11", "v2.6.0-dev.9"), Ordering::Greater);
        assert_eq!(compare_tags("1.0", "v1.0"), Ordering::Equal);
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize("patches-2.5.0.mpp"), "patches-2.5.0.mpp");
        assert_eq!(sanitize("../evil name.mpp"), ".._evil_name.mpp");
    }

    #[test]
    fn warns_about_abandoned_sources() {
        let row = |archived, missing, pushed_at, released_at| SourceRow {
            id: 1,
            name: "S".into(),
            repo: "a/b".into(),
            official: false,
            prerelease: false,
            enabled: true,
            pinned_signer: None,
            pinned_tag: None,
            latest_tag: None,
            last_checked_at: None,
            last_error: None,
            description: None,
            stars: None,
            archived,
            missing,
            pushed_at,
            released_at,
            include_new_apps: true,
        };
        let day = 86400;
        let now = 1000 * day;
        // Never asked: nothing to warn about yet.
        assert_eq!(row(false, false, None, None).warning(now), None);
        assert_eq!(row(false, false, Some(now - 30 * day), None).warning(now), None);
        assert_eq!(
            row(false, false, Some(now - 31 * day), None).warning(now),
            Some(SourceWarning::Inactive)
        );
        // Either a push or a release counts as an update.
        assert_eq!(row(false, false, Some(0), Some(now - day)).warning(now), None);
        assert_eq!(
            row(true, false, Some(now), None).warning(now),
            Some(SourceWarning::Archived)
        );
        assert_eq!(
            row(true, true, Some(now), None).warning(now),
            Some(SourceWarning::Deleted)
        );
    }
}
