use axum::{
    Router,
    extract::Request,
    http::{Extensions, HeaderMap, HeaderValue, StatusCode, Version, header},
    middleware::{self, Next},
    response::Response,
    routing::get,
};
use tower_http::{
    compression::{
        CompressionLayer,
        predicate::{Predicate, SizeAbove},
    },
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{AppState, api};

/// The full HTTP app: health check, JSON API, and the SvelteKit SPA with
/// `index.html` as the fallback for client-side routes.
pub fn router(state: AppState) -> Router {
    let web_dir = &state.config.web_dir;
    // The web build puts compressed copies next to its files.
    let spa = ServeDir::new(web_dir).precompressed_br().precompressed_gzip().fallback(
        ServeFile::new(web_dir.join("index.html"))
            .precompressed_br()
            .precompressed_gzip(),
    );
    let spa = Router::new()
        .fallback_service(spa)
        .layer(middleware::from_fn(web_cache));
    Router::new()
        .route(
            "/mcp",
            axum::routing::post(crate::mcp::handle).layer(axum::extract::DefaultBodyLimit::max(65536)),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(crate::agents::metadata),
        )
        .route("/healthz", get(|| async { "ok" }))
        .nest(
            "/api",
            api::router()
                .layer(middleware::from_fn_with_state(state.clone(), activity))
                .layer(CompressionLayer::new().compress_when(SizeAbove::new(1024).and(is_json))),
        )
        .route("/dl/{id}/{name}", get(api::builds::download_file))
        .route("/repo/{name}", get(api::repo::file))
        .route("/repo/{folder}/{name}", get(api::repo::icon))
        .route("/obtainium.json", get(api::repo::obtainium))
        .fallback_service(spa)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Only data is worth compressing: APKs and icons already are, and events must
/// reach the browser one by one.
fn is_json(_: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    let kind = headers.get(header::CONTENT_TYPE);
    kind.is_some_and(|v| v.as_bytes().starts_with(b"application/json"))
}

async fn activity(axum::extract::State(s): axum::extract::State<AppState>, req: Request, next: Next) -> Response {
    let changed = req.method() != axum::http::Method::GET
        && !req.uri().path().starts_with("/notifications")
        && !req.uri().path().starts_with("/agents");
    let response = next.run(req).await;
    if changed && response.status().is_success() {
        s.activity.notify_one()
    }
    response
}

/// Hashed build files never change, so browsers keep them. Everything else
/// (the pages) is checked each time: after an upgrade a cached page would
/// keep loading the old build's files.
async fn web_cache(req: Request, next: Next) -> Response {
    let immutable = req.uri().path().starts_with("/_app/immutable/");
    let mut res = next.run(req).await;
    let value = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    res
}
