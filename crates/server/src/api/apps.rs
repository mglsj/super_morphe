use axum::{
    Json,
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;
use serde_json::{Value, json};
use ts_rs::TS;

use super::AdminSession;
use crate::{
    AppState,
    apps::{self, AppUpdate, AppView, AvailablePackage},
    automation,
    error::{ApiError, ApiResult},
    icons,
    profiles::{self, ProfileView},
    stores::apkmirror,
    versions::{self, AppVersions},
};

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct NewApp {
    pub package_name: String,
    /// Defaults to the name the patch bundle gives the app.
    #[ts(optional)]
    pub name: Option<String>,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct NewProfile {
    pub name: String,
    /// Copy settings, selection and options from this profile.
    #[ts(optional)]
    pub copy_from: Option<i64>,
}

pub async fn list(_: AdminSession, State(state): State<AppState>) -> ApiResult<Json<Vec<AppView>>> {
    Ok(Json(apps::list(&state.db).await?))
}

pub async fn available(_: AdminSession, State(state): State<AppState>) -> ApiResult<Json<Vec<AvailablePackage>>> {
    Ok(Json(apps::available(&state).await?))
}

pub async fn get(_: AdminSession, State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::get(&state.db, id).await?))
}

pub async fn create(
    _: AdminSession,
    State(state): State<AppState>,
    Json(body): Json<NewApp>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(
        apps::create(&state, &body.package_name, body.name.as_deref()).await?,
    ))
}

pub async fn update(
    _: AdminSession,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<AppUpdate>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::update(&state.db, id, body).await?))
}

pub async fn clear_signer(
    _: AdminSession,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::clear_signer(&state.db, id).await?))
}

pub async fn delete(_: AdminSession, State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    apps::delete(&state, id).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn create_profile(
    _: AdminSession,
    State(state): State<AppState>,
    Path(app_id): Path<i64>,
    Json(body): Json<NewProfile>,
) -> ApiResult<Json<ProfileView>> {
    Ok(Json(
        profiles::create(&state.db, app_id, &body.name, body.copy_from).await?,
    ))
}

pub async fn app_versions(
    _: AdminSession,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppVersions>> {
    Ok(Json(versions::list(&state, id).await?))
}

/// Asks the app's stores for versions now.
pub async fn check_app(
    _: AdminSession,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppVersions>> {
    automation::check_app(&state, id).await?;
    Ok(Json(versions::list(&state, id).await?))
}

/// `/api/icons/<package>`: the app's icon. Visitors of the downloads page get
/// it for the apps listed there.
pub async fn icon(
    admin: Result<AdminSession, ApiError>,
    State(state): State<AppState>,
    Path(package): Path<String>,
) -> ApiResult<impl IntoResponse> {
    if let Err(e) = admin
        && !icons::is_public(&state, &package).await?
    {
        return Err(e);
    }
    let icon = icons::get(&state, &package).await?;
    Ok((
        [
            (header::CONTENT_TYPE, icon.content_type.to_owned()),
            (header::CACHE_CONTROL, format!("private, max-age={}", icon.max_age)),
        ],
        icon.bytes,
    ))
}

/// The build to find on APKMirror.
#[derive(Deserialize)]
pub struct WantedBuild {
    version: String,
    abi: String,
    code: Option<i64>,
}

/// `/api/apkmirror/<package>`: sends the browser to APKMirror's page for the
/// exact build, or to its search when the page isn't known.
pub async fn apkmirror(
    _: AdminSession,
    State(state): State<AppState>,
    Path(package): Path<String>,
    Query(wanted): Query<WantedBuild>,
) -> ApiResult<impl IntoResponse> {
    let WantedBuild { version, abi, code } = wanted;
    if !apps::valid_package_name(&package) || version.len() > 100 || abi.len() > 20 {
        return Err(ApiError::NotFound);
    }
    let found = state
        .services
        .stores
        .apkmirror_page(&package, &version, &abi, code)
        .await;
    let page = found.unwrap_or_else(|e| {
        tracing::warn!(error=?e, package, "could not look up the APKMirror page");
        None
    });
    let target = page.unwrap_or_else(|| apkmirror::search_url(&package, &version));
    Ok(([(header::CACHE_CONTROL, "no-store")], Redirect::to(&target)))
}
