//! Builds: a queue in SQLite run one at a time by [`worker`], with live
//! status and log lines sent to [`Events`] subscribers.

pub mod package;
pub mod plan;
pub mod retention;
pub mod worker;

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use tokio::sync::{Notify, broadcast};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::{
    AppState, apk_files,
    error::{ApiError, ApiResult},
    morphe::PatchReport,
    profiles,
    versions::{Availability, Found},
};

type Result<T> = ApiResult<T>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, TS)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
#[ts(export)]
pub enum BuildStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl BuildStatus {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, TS)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
#[ts(export)]
pub enum BuildTrigger {
    Manual,
    Rebuild,
    /// A new app version or bundle (step 5).
    Auto,
}

/// What a build used, recorded when it starts.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BuildPlan {
    pub apk_file_id: i64,
    /// The APK as uploaded, kept in case the upload is deleted later.
    pub apk_name: String,
    pub apk_sha256: String,
    pub bundles: Vec<PlannedBundle>,
    pub patches: Vec<plan::PlannedPatch>,
    /// Selected but not made for this app version.
    pub skipped: Vec<String>,
    /// Architectures kept; all when absent.
    pub abis: Option<Vec<String>>,
    #[serde(default)]
    pub architecture_warning: Option<String>,
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlannedBundle {
    pub source_id: i64,
    pub source_name: String,
    /// `owner/name` on GitHub; absent in builds from before it was recorded.
    #[serde(default)]
    pub repo: Option<String>,
    pub version: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, FromRow, TS)]
#[ts(export)]
pub struct BuildView {
    pub id: i64,
    pub profile_id: i64,
    pub profile_name: String,
    pub app_id: i64,
    pub app_name: String,
    pub package_name: String,
    pub trigger: BuildTrigger,
    pub status: BuildStatus,
    pub apk_file_id: Option<i64>,
    pub app_version: Option<String>,
    /// Version fixed at queue time for automatic and architecture-specific builds.
    pub target_version: Option<String>,
    /// Set when each architecture gets its own build.
    pub target_abi: Option<String>,
    /// The original's version code that architecture needs.
    pub target_code: Option<i64>,
    /// The patched APK's version code: the original's, raised for rebuilds.
    pub version_code: Option<i64>,
    #[sqlx(json(nullable))]
    pub plan: Option<BuildPlan>,
    pub tool_version: Option<String>,
    #[sqlx(json(nullable))]
    pub report: Option<PatchReport>,
    pub error: Option<String>,
    /// Set when the build failed for want of the original APK: the version
    /// it needed, or empty when none was known.
    pub missing_apk: Option<String>,
    /// File name of the patched APK, when the build succeeded.
    pub artifact_name: Option<String>,
    pub sha256: Option<String>,
    pub size: Option<i64>,
    pub queued_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    #[serde(skip)]
    #[ts(skip)]
    pub artifact_key: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub log_key: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub icon_key: Option<String>,
}

macro_rules! select_builds {
    ($rest:literal) => {
        concat!(
            "SELECT b.id, b.profile_id, p.name AS profile_name, a.id AS app_id, a.name AS app_name, a.package_name, ",
            "b.trigger, b.status, b.apk_file_id, b.app_version, b.target_version, b.target_abi, b.target_code, b.version_code, b.plan, b.tool_version, b.report, b.error, b.missing_apk, ",
            "b.artifact_name, b.sha256, b.size, b.queued_at, b.started_at, b.finished_at, b.artifact_key, b.log_key, b.icon_key ",
            "FROM build b JOIN profile p ON p.id = b.profile_id JOIN app a ON a.id = p.app_id ",
            $rest
        )
    };
}

/// Starts a log line that begins a step of a build:
/// `::phase::<unix ms> <name>`. The web page splits the log into steps on it.
pub const PHASE_MARKER: &str = "::phase::";

/// A change pushed to `/api/events` subscribers.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Event {
    Notifications,
    /// A build was queued, started or finished. Fetch it for the details.
    Build {
        id: i64,
        profile_id: i64,
        status: BuildStatus,
    },
    /// Log line `index` (counting from 0) of a running build.
    BuildLog {
        id: i64,
        index: usize,
        line: String,
    },
}

/// The running build, if any.
struct Running {
    id: i64,
    cancel: CancellationToken,
    log: Arc<Mutex<Vec<String>>>,
}

#[derive(Default)]
struct Slot {
    current: Option<Running>,
    /// Builds cancelled after the worker claimed them but before they started.
    cancel_on_start: HashSet<i64>,
}

/// Queue wake-ups, the running build and the event stream.
pub struct Builds {
    pub(crate) wake: Notify,
    slot: Mutex<Slot>,
    events: broadcast::Sender<Event>,
}

impl Default for Builds {
    fn default() -> Self {
        Self {
            wake: Notify::new(),
            slot: Mutex::default(),
            events: broadcast::channel(1024).0,
        }
    }
}

impl Builds {
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub(crate) fn send(&self, event: Event) {
        // No subscribers is fine.
        let _ = self.events.send(event);
    }

    fn log_lines(&self, id: i64) -> Option<Vec<String>> {
        let slot = self.slot.lock().unwrap();
        slot.current
            .as_ref()
            .filter(|r| r.id == id)
            .map(|r| r.log.lock().unwrap().clone())
    }

    /// Makes `id` the running build; its token is already cancelled if a
    /// cancel arrived since the worker claimed it.
    fn start(&self, id: i64) -> (CancellationToken, Arc<Mutex<Vec<String>>>) {
        let mut slot = self.slot.lock().unwrap();
        let cancel = CancellationToken::new();
        if slot.cancel_on_start.remove(&id) {
            cancel.cancel();
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        slot.current = Some(Running {
            id,
            cancel: cancel.clone(),
            log: log.clone(),
        });
        (cancel, log)
    }

    fn stop(&self) {
        self.slot.lock().unwrap().current = None;
    }

    /// Stops build `id`, which the database says is running: now, or when
    /// the worker starts it.
    fn cancel_claimed(&self, id: i64) {
        let mut slot = self.slot.lock().unwrap();
        match &slot.current {
            Some(r) if r.id == id => r.cancel.cancel(),
            _ => {
                slot.cancel_on_start.insert(id);
            }
        }
    }

    /// Stops the running build if `matches` says so.
    fn cancel_running(&self, matches: impl Fn(i64) -> bool) {
        if let Some(r) = self.slot.lock().unwrap().current.as_ref()
            && matches(r.id)
        {
            r.cancel.cancel();
        }
    }
}

pub async fn get(db: &SqlitePool, id: i64) -> Result<BuildView> {
    sqlx::query_as(select_builds!("WHERE b.id = ?"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(ApiError::NotFound)
}

#[derive(Debug, Default, Deserialize, TS)]
#[ts(export)]
pub struct BuildFilter {
    #[ts(optional)]
    pub app_id: Option<i64>,
    #[ts(optional)]
    pub profile_id: Option<i64>,
    /// Builds with a smaller id, for paging.
    #[ts(optional)]
    pub before: Option<i64>,
    #[ts(optional)]
    pub limit: Option<i64>,
}

/// Newest first.
pub async fn list(db: &SqlitePool, f: &BuildFilter) -> Result<Vec<BuildView>> {
    Ok(sqlx::query_as(select_builds!(
        "WHERE (?1 IS NULL OR a.id = ?1) AND (?2 IS NULL OR b.profile_id = ?2) AND (?3 IS NULL OR b.id < ?3)
         ORDER BY b.id DESC LIMIT ?4"
    ))
    .bind(f.app_id)
    .bind(f.profile_id)
    .bind(f.before)
    .bind(f.limit.unwrap_or(50).clamp(1, 200))
    .fetch_all(db)
    .await?)
}

/// Queues a build of the profile. `apk_file_id` picks the APK; otherwise
/// the worker uses the newest upload of the profile's target version.
pub async fn enqueue(
    state: &AppState,
    profile_id: i64,
    trigger: BuildTrigger,
    apk_file_id: Option<i64>,
) -> Result<BuildView> {
    let mut targets = Vec::new();
    if apk_file_id.is_none() {
        let sel = crate::selection::get(state, profile_id).await?;
        if let Some(version) = &sel.target_version {
            targets = variant_targets(&sel, version);
        }
    }
    let ids = insert(state, profile_id, trigger, apk_file_id, targets).await?;
    get(&state.db, *ids.last().unwrap()).await
}

struct Target {
    version: String,
    fingerprint: String,
    variant: Option<(&'static str, i64)>,
}

fn variant_targets(sel: &crate::selection::ProfileSelection, version: &str) -> Vec<Target> {
    sel.wanted(Some(version))
        .variants()
        .into_iter()
        .map(|(abi, code)| Target {
            version: version.into(),
            fingerprint: fingerprint(version, sel, Some(code)),
            variant: Some((abi, code)),
        })
        .collect()
}

/// Queues what changed since the profile's last builds, as far as the APKs
/// can be had: a build that can't get its APK would only fail.
pub(crate) async fn enqueue_auto(
    state: &AppState,
    sel: &crate::selection::ProfileSelection,
    version: &str,
    available: &Availability,
) -> Result<Vec<i64>> {
    let profile_id = sel.profile.id;
    let wanted = sel.wanted(Some(version));
    let mut targets = variant_targets(sel, version);
    if !targets.is_empty() {
        targets.retain(|t| {
            t.variant
                .is_some_and(|(_, code)| available.find(version, &[code]) == Found::Yes)
        });
    } else if available.suits(version, &wanted) == Found::Yes {
        // The stored build it would use, so a better one that turns up counts as a change.
        let code = match wanted.codes() {
            [] => None,
            codes => apk_files::pick(&state.db, sel.app.id, Some(version), codes, false)
                .await?
                .and_then(|apk| apk.version_code),
        };
        targets.push(Target {
            version: version.into(),
            fingerprint: fingerprint(version, sel, code),
            variant: None,
        });
    }
    let mut pending = Vec::new();
    for target in targets {
        if last_fingerprint(&state.db, profile_id, target.variant.map(|v| v.0))
            .await?
            .as_ref()
            != Some(&target.fingerprint)
        {
            pending.push(target);
        }
    }
    if pending.is_empty() {
        return Ok(vec![]);
    }
    insert(state, profile_id, BuildTrigger::Auto, None, pending).await
}

/// A matching APK variant and the bundle contents can change independently of version names.
pub fn fingerprint(app_version: &str, sel: &crate::selection::ProfileSelection, version_code: Option<i64>) -> String {
    let mut bundles: Vec<String> = sel
        .sources
        .iter()
        .filter_map(|s| s.bundle_sha256.as_ref().map(|v| format!("{}={v}", s.source_id)))
        .collect();
    bundles.sort();
    let variant = version_code.filter(|code| sel.wanted(Some(app_version)).accepts(*code));
    format!("{app_version}|{variant:?}|{}", bundles.join(","))
}

/// The fingerprint of the profile's last build that counts for change
/// detection. Cancelled builds don't count, nor builds that failed without
/// an APK (a store was down, or a manual build stopped early): the next
/// check tries again.
async fn last_fingerprint(db: &SqlitePool, profile_id: i64, abi: Option<&str>) -> Result<Option<String>> {
    let fp: Option<String> = sqlx::query_scalar(
        "SELECT fingerprint FROM build WHERE profile_id = ? AND target_abi IS ? AND fingerprint IS NOT NULL AND status != ?
             AND NOT (status = ? AND apk_file_id IS NULL)
         ORDER BY id DESC LIMIT 1",
    )
    .bind(profile_id)
    .bind(abi)
    .bind(BuildStatus::Cancelled)
    .bind(BuildStatus::Failed)
    .fetch_optional(db)
    .await?;
    Ok(fp)
}

async fn insert(
    state: &AppState,
    profile_id: i64,
    trigger: BuildTrigger,
    apk_file_id: Option<i64>,
    targets: Vec<Target>,
) -> Result<Vec<i64>> {
    let profile = profiles::get(&state.db, profile_id).await?;
    let requested_key = if let Some(id) = apk_file_id {
        let apk = apk_files::load(&state.db, id).await?;
        if apk.app_id != profile.app_id {
            return Err(ApiError::BadRequest("that APK belongs to another app".into()));
        }
        Some(apk.file_key)
    } else {
        None
    };
    // Check the object identity too, in case a deleted APK's row id was reused.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let active: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM build WHERE profile_id=? AND status IN ('queued','running'))")
            .bind(profile_id)
            .fetch_one(&mut *tx)
            .await?;
    if active {
        return Err(ApiError::Conflict("this profile already has a build queued or running"));
    }
    let mut ids = Vec::new();
    // A plain build has one row without a pinned target.
    let plain = targets.is_empty().then_some(None);
    for target in targets.iter().map(Some).chain(plain) {
        let variant = target.and_then(|t| t.variant);
        let result = sqlx::query(
            "INSERT INTO build (profile_id, trigger, status, apk_file_id, target_version, fingerprint,
                                queued_at, target_abi, target_code)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, unixepoch(), ?8, ?9
             WHERE ?4 IS NULL OR EXISTS (SELECT 1 FROM apk_file WHERE id = ?4 AND file_key = ?7)",
        )
        .bind(profile_id)
        .bind(trigger)
        .bind(BuildStatus::Queued)
        .bind(apk_file_id)
        .bind(target.map(|t| &t.version))
        .bind(target.map(|t| &t.fingerprint))
        .bind(&requested_key)
        .bind(variant.map(|v| v.0))
        .bind(variant.map(|v| v.1))
        .execute(&mut *tx)
        .await;
        match result {
            Ok(r) if r.rows_affected() == 0 => return Err(ApiError::NotFound),
            Ok(r) => ids.push(r.last_insert_rowid()),
            Err(sqlx::Error::Database(e)) if e.is_foreign_key_violation() => return Err(ApiError::NotFound),
            Err(e) => return Err(e.into()),
        }
    }
    tx.commit().await?;
    for &id in &ids {
        state.builds.send(Event::Build {
            id,
            profile_id,
            status: BuildStatus::Queued,
        });
    }
    state.builds.wake.notify_one();
    Ok(ids)
}

/// Queues the same profile with the same APK again. The current selection
/// and bundles are used, not the old build's.
pub async fn rebuild(state: &AppState, id: i64) -> Result<BuildView> {
    let old = get(&state.db, id).await?;
    let old_missed_its_apk = old.missing_apk.is_some();
    // The worker records the APK and its version together when it picks one.
    if old.apk_file_id.is_none() && old.app_version.is_some() && !old_missed_its_apk {
        return Err(ApiError::Conflict("the APK this build used has been deleted"));
    }
    // Preserve the architecture when rebuilding a single member of a pair.
    if let Some(version) = &old.target_version {
        let abi: Option<String> = sqlx::query_scalar("SELECT target_abi FROM build WHERE id=?")
            .bind(id)
            .fetch_one(&state.db)
            .await?;
        if let Some(abi) = abi {
            let sel = crate::selection::get(state, old.profile_id).await?;
            if let Some(target) = variant_targets(&sel, version)
                .into_iter()
                .find(|t| t.variant.is_some_and(|(a, _)| a == abi))
            {
                let ids = insert(state, old.profile_id, BuildTrigger::Rebuild, None, vec![target]).await?;
                return get(&state.db, ids[0]).await;
            }
        }
    }
    // A build that failed for want of the right APK looks for it again,
    // instead of failing with the same one.
    if old_missed_its_apk {
        return enqueue(state, old.profile_id, BuildTrigger::Rebuild, None).await;
    }
    enqueue(state, old.profile_id, BuildTrigger::Rebuild, old.apk_file_id).await
}

pub async fn cancel(state: &AppState, id: i64) -> Result<BuildView> {
    let build = get(&state.db, id).await?;
    let dequeued = sqlx::query("UPDATE build SET status = ?, finished_at = unixepoch() WHERE id = ? AND status = ?")
        .bind(BuildStatus::Cancelled)
        .bind(id)
        .bind(BuildStatus::Queued)
        .execute(&state.db)
        .await?;
    if dequeued.rows_affected() == 1 {
        state.builds.send(Event::Build {
            id,
            profile_id: build.profile_id,
            status: BuildStatus::Cancelled,
        });
    } else {
        // Not queued (any more): the worker may have just claimed it.
        match get(&state.db, id).await?.status {
            // The worker records the outcome.
            BuildStatus::Running => state.builds.cancel_claimed(id),
            _ => return Err(ApiError::Conflict("the build has already finished")),
        }
    }
    get(&state.db, id).await
}

/// Deletes a finished build and its files.
pub async fn delete(state: &AppState, id: i64) -> Result<()> {
    let build = get(&state.db, id).await?;
    if !build.status.is_finished() {
        return Err(ApiError::Conflict("cancel the build first"));
    }
    sqlx::query("DELETE FROM build WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await?;
    delete_files(
        state,
        [build.artifact_key, build.log_key, build.icon_key]
            .into_iter()
            .flatten(),
    )
    .await;
    Ok(())
}

/// The build's log: live lines while it runs, the stored log after.
pub async fn log(state: &AppState, id: i64) -> Result<Vec<String>> {
    if let Some(lines) = state.builds.log_lines(id) {
        return Ok(lines);
    }
    let build = get(&state.db, id).await?;
    match build.log_key {
        Some(key) => {
            let bytes = state.storage.get_bytes(&key).await?;
            Ok(String::from_utf8_lossy(&bytes).lines().map(str::to_owned).collect())
        }
        None => Ok(Vec::new()),
    }
}

/// A build's id and the keys of its artifact, log and icon.
#[derive(FromRow)]
pub(crate) struct BuildFiles {
    pub id: i64,
    artifact_key: Option<String>,
    log_key: Option<String>,
    icon_key: Option<String>,
}

impl BuildFiles {
    /// The stored files of `builds`.
    pub(crate) fn keys(builds: Vec<BuildFiles>) -> Vec<String> {
        builds
            .into_iter()
            .flat_map(|b| [b.artifact_key, b.log_key, b.icon_key])
            .flatten()
            .collect()
    }
}

/// The builds of profiles about to be deleted: read before the delete,
/// cleaned up with [`ProfileBuilds::remove`] after it.
pub(crate) struct ProfileBuilds {
    ids: Vec<i64>,
    keys: Vec<String>,
}

impl ProfileBuilds {
    pub(crate) async fn of(db: &SqlitePool, profile_ids: &[i64]) -> Result<Self> {
        let ids = serde_json::to_string(profile_ids).map_err(anyhow::Error::from)?;
        let rows: Vec<BuildFiles> = sqlx::query_as(
            "SELECT id, artifact_key, log_key, icon_key FROM build WHERE profile_id IN (SELECT value FROM json_each(?))",
        )
        .bind(&ids)
        .fetch_all(db)
        .await?;
        Ok(Self {
            ids: rows.iter().map(|r| r.id).collect(),
            keys: BuildFiles::keys(rows),
        })
    }

    /// Stops the one running, if any, and deletes the stored files.
    pub(crate) async fn remove(self, state: &AppState) {
        state.builds.cancel_running(|running| self.ids.contains(&running));
        delete_files(state, self.keys).await;
    }
}

pub(crate) async fn delete_files(state: &AppState, keys: impl IntoIterator<Item = String>) {
    for key in keys {
        if let Err(e) = state.storage.delete(&key).await {
            tracing::warn!(error = ?e, key, "could not delete a build file");
        }
    }
}

/// Latest successful build of each enabled profile, for the public downloads page.
#[derive(Debug, Clone, Serialize, FromRow, TS)]
#[ts(export)]
pub struct Download {
    pub build_id: i64,
    pub app_name: String,
    pub package_name: String,
    pub icon_color: Option<String>,
    pub profile_name: String,
    pub app_version: String,
    pub file_name: String,
    pub sha256: String,
    pub size: i64,
    pub built_at: i64,
    /// Path of the file, relative to the server.
    #[sqlx(skip)]
    pub url: String,
    /// What it was patched with.
    #[sqlx(skip)]
    pub sources: Vec<DownloadSource>,
}

/// A patch source used in a download, and its patches in it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DownloadSource {
    pub name: String,
    /// `owner/name` on GitHub.
    pub repo: Option<String>,
    /// The bundle's version.
    pub version: String,
    /// Names only: option values may be private.
    pub patches: Vec<String>,
}

/// The sources of a build whose patches were applied, for the public page.
fn download_sources(
    plan: BuildPlan,
    report: Option<PatchReport>,
    repos: &HashMap<i64, (String, String)>,
) -> Vec<DownloadSource> {
    let applied: Option<HashSet<String>> = report
        .map(|r| r.applied_patches.into_iter().collect::<HashSet<_>>())
        .filter(|a| !a.is_empty());
    plan.bundles
        .into_iter()
        .map(|b| DownloadSource {
            patches: plan
                .patches
                .iter()
                .filter(|p| p.source_id == b.source_id && applied.as_ref().is_none_or(|a| a.contains(&p.name)))
                .map(|p| p.name.clone())
                .collect(),
            // Ids of deleted sources can be reused, so an older build's repo
            // is looked up only if the name still matches.
            repo: b.repo.or_else(|| {
                repos
                    .get(&b.source_id)
                    .filter(|(name, _)| *name == b.source_name)
                    .map(|(_, repo)| repo.clone())
            }),
            name: b.source_name,
            version: b.version,
        })
        .filter(|s| !s.patches.is_empty())
        .collect()
}

pub async fn downloads(db: &SqlitePool) -> Result<Vec<Download>> {
    let mut rows: Vec<Download> = sqlx::query_as(
        "SELECT b.id AS build_id, a.name AS app_name, a.package_name, a.icon_color, p.name AS profile_name,
                b.app_version, b.artifact_name AS file_name, b.sha256, b.size, b.finished_at AS built_at
         FROM build b JOIN profile p ON p.id = b.profile_id JOIN app a ON a.id = p.app_id
         WHERE p.enabled = 1
           AND b.id = (SELECT MAX(id) FROM build WHERE profile_id = p.id AND status = ? AND artifact_key IS NOT NULL)
         ORDER BY a.name COLLATE NOCASE, p.name COLLATE NOCASE",
    )
    .bind(BuildStatus::Succeeded)
    .fetch_all(db)
    .await?;
    let repos: HashMap<i64, (String, String)> =
        sqlx::query_as::<_, (i64, String, String)>("SELECT id, name, repo FROM patch_source")
            .fetch_all(db)
            .await?
            .into_iter()
            .map(|(id, name, repo)| (id, (name, repo)))
            .collect();
    for d in &mut rows {
        d.url = download_path(d.build_id, &d.file_name);
        let (plan, report): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT plan, report FROM build WHERE id = ?")
                .bind(d.build_id)
                .fetch_one(db)
                .await?;
        // A record this version can't read just leaves the list out.
        if let Some(plan) = plan.and_then(|p| serde_json::from_str(&p).ok()) {
            d.sources = download_sources(plan, report.and_then(|r| serde_json::from_str(&r).ok()), &repos);
        }
    }
    Ok(rows)
}

pub fn download_path(build_id: i64, file_name: &str) -> String {
    format!("/dl/{build_id}/{file_name}")
}

/// The stored artifact of a succeeded build, if `name` matches it.
/// A build's patched APK: its storage key and file name.
#[derive(Debug, Clone)]
pub struct Artifact {
    pub key: String,
    pub name: String,
}

/// The artifact of a build the public downloads page lists (the latest
/// succeeded build of an enabled profile), if `name` matches it. Older
/// builds are only downloadable by the admin ([`artifact`]).
pub async fn public_artifact(db: &SqlitePool, id: i64, name: &str) -> Result<Artifact> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT b.artifact_key, b.artifact_name FROM build b JOIN profile p ON p.id = b.profile_id
         WHERE b.id = ?1 AND b.artifact_name = ?2 AND p.enabled = 1
           AND b.id = (SELECT MAX(id) FROM build WHERE profile_id = p.id AND status = ?3)",
    )
    .bind(id)
    .bind(name)
    .bind(BuildStatus::Succeeded)
    .fetch_optional(db)
    .await?;
    row.map(|(key, name)| Artifact { key, name }).ok_or(ApiError::NotFound)
}

/// Any succeeded build's artifact.
pub async fn artifact(db: &SqlitePool, id: i64) -> Result<Artifact> {
    let b = get(db, id).await?;
    match (b.artifact_key, b.artifact_name) {
        (Some(key), Some(name)) => Ok(Artifact { key, name }),
        _ => Err(ApiError::NotFound),
    }
}
