//! Patch sources: adding, refreshing, pinning, signature checks, browsing.

mod common;

use axum::http::StatusCode;
use common::{OFFICIAL_REPO, OFFICIAL_SIGNER, bundle_bytes, spawn};
use serde_json::{Value, json};

fn source<'a>(list: &'a Value, repo: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|s| s["repo"] == repo)
        .unwrap_or_else(|| panic!("no source {repo}"))
}

#[tokio::test]
async fn requires_login() {
    let t = spawn().await;
    t.setup().await;
    assert_eq!(
        t.call("GET", "/api/sources", None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        t.call("POST", "/api/sources/1/refresh", None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn official_source_is_preconfigured() {
    let t = spawn().await;
    let c = t.setup().await;
    let r = t.call("GET", "/api/sources", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK);
    let s = source(&r.body, OFFICIAL_REPO);
    assert_eq!(s["official"], true);
    assert_eq!(s["pinned_signer"], OFFICIAL_SIGNER);
    assert!(s["bundle"].is_null());
}

#[tokio::test]
async fn refresh_pins_latest_stable_and_reads_patches() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "patches-1.0.0.mpp",
        bundle_bytes("1.0.0", Some(OFFICIAL_SIGNER)),
    );
    t.github.publish(
        OFFICIAL_REPO,
        "v1.1.0-dev.1",
        true,
        "patches-1.1.0-dev.1.mpp",
        bundle_bytes("1.1.0-dev.1", Some(OFFICIAL_SIGNER)),
    );

    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["pinned_tag"], "v1.0.0");
    assert_eq!(r.body["latest_tag"], "v1.0.0");
    assert_eq!(r.body["update_available"], false);
    assert_eq!(r.body["bundle"]["version"], "1.0.0");
    assert_eq!(r.body["bundle"]["patch_count"], 2);
    assert!(r.body["last_error"].is_null());

    let b = t.call("GET", "/api/sources/1/bundle", None, Some(&c)).await;
    assert_eq!(b.status, StatusCode::OK, "{:?}", b.body);
    assert_eq!(b.body["patches"].as_array().unwrap().len(), 2);
    assert_eq!(b.body["packages"][0]["package_name"], "com.google.android.youtube");
    assert_eq!(b.body["packages"][0]["recommended_version"], "20.1.0");
    assert_eq!(b.body["manifest"]["version"], "1.0.0");
}

#[tokio::test]
async fn prerelease_toggle_follows_dev_releases() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "p.mpp",
        bundle_bytes("1.0.0", Some(OFFICIAL_SIGNER)),
    );
    t.github.publish(
        OFFICIAL_REPO,
        "v1.1.0-dev.1",
        true,
        "p.mpp",
        bundle_bytes("1.1.0-dev.1", Some(OFFICIAL_SIGNER)),
    );

    let r = t
        .call("PATCH", "/api/sources/1", Some(json!({"prerelease": true})), Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.body["pinned_tag"], "v1.1.0-dev.1");
}

#[tokio::test]
async fn new_release_is_offered_not_applied_until_asked() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "p.mpp",
        bundle_bytes("1.0.0", Some(OFFICIAL_SIGNER)),
    );
    t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;

    t.github.publish(
        OFFICIAL_REPO,
        "v1.2.0",
        false,
        "p.mpp",
        bundle_bytes("1.2.0", Some(OFFICIAL_SIGNER)),
    );
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.body["pinned_tag"], "v1.0.0");
    assert_eq!(r.body["latest_tag"], "v1.2.0");
    assert_eq!(r.body["update_available"], true);
    assert_eq!(r.body["bundle"]["version"], "1.0.0");

    let r = t.call("POST", "/api/sources/1/apply-update", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["pinned_tag"], "v1.2.0");
    assert_eq!(r.body["update_available"], false);
    assert_eq!(r.body["bundle"]["version"], "1.2.0");
}

#[tokio::test]
async fn official_bundle_with_wrong_signer_is_rejected() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "p.mpp",
        bundle_bytes("1.0.0", Some("attackerKey=")),
    );

    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{:?}", r.body);
    assert!(r.body["error"].as_str().unwrap().contains("sign"), "{:?}", r.body);

    let list = t.call("GET", "/api/sources", None, Some(&c)).await;
    let s = source(&list.body, OFFICIAL_REPO);
    assert!(s["bundle"].is_null());
    assert!(s["last_error"].as_str().unwrap().contains("sign"));
    assert_eq!(
        t.call("GET", "/api/sources/1/bundle", None, Some(&c)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn unsigned_official_bundle_is_rejected() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github
        .publish(OFFICIAL_REPO, "v1.0.0", false, "p.mpp", bundle_bytes("1.0.0", None));
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn custom_source_pins_signer_on_first_use() {
    let t = spawn().await;
    let c = t.setup().await;
    let r = t
        .call(
            "POST",
            "/api/sources",
            Some(json!({"repo": "https://github.com/someone/my-patches.git"})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["repo"], "someone/my-patches");
    assert_eq!(r.body["name"], "my-patches");
    let id = r.body["id"].as_i64().unwrap();

    t.github.publish(
        "someone/my-patches",
        "v1",
        false,
        "p.mpp",
        bundle_bytes("1", Some("keyA=")),
    );
    let r = t
        .call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["pinned_signer"], "keyA=");

    t.github.publish(
        "someone/my-patches",
        "v2",
        false,
        "p.mpp",
        bundle_bytes("2", Some("keyB=")),
    );
    t.call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;
    let r = t
        .call("POST", &format!("/api/sources/{id}/apply-update"), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{:?}", r.body);

    // Still on the old, trusted bundle.
    let list = t.call("GET", "/api/sources", None, Some(&c)).await;
    assert_eq!(source(&list.body, "someone/my-patches")["bundle"]["version"], "1");
    assert_eq!(source(&list.body, "someone/my-patches")["pinned_tag"], "v1");
}

#[tokio::test]
async fn unsigned_custom_bundles_are_allowed_but_flagged() {
    let t = spawn().await;
    let c = t.setup().await;
    let id = t
        .call("POST", "/api/sources", Some(json!({"repo": "a/b"})), Some(&c))
        .await
        .body["id"]
        .as_i64()
        .unwrap();
    t.github.publish("a/b", "v1", false, "p.mpp", bundle_bytes("1", None));
    let r = t
        .call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert!(r.body["pinned_signer"].is_null());
    assert!(r.body["bundle"]["signer"].is_null());
}

#[tokio::test]
async fn adding_sources_validates_input() {
    let t = spawn().await;
    let c = t.setup().await;
    let bad = t
        .call("POST", "/api/sources", Some(json!({"repo": "not a repo"})), Some(&c))
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let dup = t
        .call("POST", "/api/sources", Some(json!({"repo": OFFICIAL_REPO})), Some(&c))
        .await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    let named = t
        .call(
            "POST",
            "/api/sources",
            Some(json!({"repo": "x/y", "name": "  Mine  "})),
            Some(&c),
        )
        .await;
    assert_eq!(named.body["name"], "Mine");
}

#[tokio::test]
async fn refresh_without_releases_reports_error() {
    let t = spawn().await;
    let c = t.setup().await;
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY);
    assert!(r.body["error"].as_str().unwrap().contains(".mpp"), "{:?}", r.body);
}

#[tokio::test]
async fn delete_custom_but_not_official() {
    let t = spawn().await;
    let c = t.setup().await;
    let id = t
        .call("POST", "/api/sources", Some(json!({"repo": "a/b"})), Some(&c))
        .await
        .body["id"]
        .as_i64()
        .unwrap();
    t.github.publish("a/b", "v1", false, "p.mpp", bundle_bytes("1", None));
    t.call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;

    assert_eq!(
        t.call("DELETE", &format!("/api/sources/{id}"), None, Some(&c))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        t.call("DELETE", "/api/sources/1", None, Some(&c)).await.status,
        StatusCode::CONFLICT
    );
    let list = t.call("GET", "/api/sources", None, Some(&c)).await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);
    assert_eq!(
        t.call("DELETE", "/api/sources/999", None, Some(&c)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn disabled_source_can_be_toggled() {
    let t = spawn().await;
    let c = t.setup().await;
    let r = t
        .call(
            "PATCH",
            "/api/sources/1",
            Some(json!({"enabled": false, "name": "Official"})),
            Some(&c),
        )
        .await;
    assert_eq!(r.body["enabled"], false);
    assert_eq!(r.body["name"], "Official");
    let blank = t
        .call("PATCH", "/api/sources/1", Some(json!({"name": "  "})), Some(&c))
        .await;
    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reused_asset_name_does_not_overwrite_pinned_bundle() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "patches.mpp",
        bundle_bytes("1.0.0", Some(OFFICIAL_SIGNER)),
    );
    t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.1.0",
        false,
        "patches.mpp",
        bundle_bytes("1.1.0", Some(OFFICIAL_SIGNER)),
    );
    t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    t.call("POST", "/api/sources/1/apply-update", None, Some(&c)).await;

    let keys: Vec<(String,)> = sqlx::query_as("SELECT file_key FROM bundle ORDER BY tag")
        .fetch_all(&t.state.db)
        .await
        .unwrap();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0].0, keys[1].0, "each release must have its own file");
    let files = t.state.config.files_dir();
    for (key,) in keys {
        assert!(files.join(&key).is_file(), "{key} missing");
    }
}

#[tokio::test]
async fn turning_prereleases_off_does_not_offer_a_downgrade() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        OFFICIAL_REPO,
        "v1.0.0",
        false,
        "p.mpp",
        bundle_bytes("1.0.0", Some(OFFICIAL_SIGNER)),
    );
    t.github.publish(
        OFFICIAL_REPO,
        "v1.1.0-dev.1",
        true,
        "p.mpp",
        bundle_bytes("1.1.0-dev.1", Some(OFFICIAL_SIGNER)),
    );
    t.call("PATCH", "/api/sources/1", Some(json!({"prerelease": true})), Some(&c))
        .await;
    t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;

    t.call("PATCH", "/api/sources/1", Some(json!({"prerelease": false})), Some(&c))
        .await;
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.body["pinned_tag"], "v1.1.0-dev.1");
    assert_eq!(r.body["latest_tag"], "v1.0.0");
    assert_eq!(r.body["update_available"], false);

    // The stable release that follows the pre-release is an update.
    t.github.publish(
        OFFICIAL_REPO,
        "v1.1.0",
        false,
        "p.mpp",
        bundle_bytes("1.1.0", Some(OFFICIAL_SIGNER)),
    );
    let r = t.call("POST", "/api/sources/1/refresh", None, Some(&c)).await;
    assert_eq!(r.body["update_available"], true);
}

#[tokio::test]
async fn get_one_source() {
    let t = spawn().await;
    let c = t.setup().await;
    let r = t.call("GET", "/api/sources/1", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["repo"], OFFICIAL_REPO);
    assert_eq!(
        t.call("GET", "/api/sources/999", None, Some(&c)).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        t.call("GET", "/api/sources/1", None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

/// A bundle with one patch per package, and a universal one.
fn bundle_for(tag: &str, packages: &[&str]) -> Vec<u8> {
    let mut patches: Vec<Value> = packages
        .iter()
        .map(|p| {
            let mut patch = common::yt_patch(&format!("Patch {p}"), true, json!([]));
            patch["compatiblePackages"][0]["packageName"] = json!(p);
            patch
        })
        .collect();
    patches.push(
        json!({"name": "Anywhere", "description": null, "default": false, "category": null,
        "compatiblePackages": null, "dependencies": [], "options": []}),
    );
    common::bundle_with(tag, None, json!(patches))
}

async fn add_source(t: &common::TestApp, c: &str, repo: &str) -> i64 {
    let r = t
        .call("POST", "/api/sources", Some(json!({"repo": repo})), Some(c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    r.body["id"].as_i64().unwrap()
}

#[tokio::test]
async fn abandoned_repositories_are_flagged() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github
        .publish("a/b", "v1", false, "p.mpp", bundle_for("1", &["com.x.one"]));
    let id = add_source(&t, &c, "a/b").await;
    let info = |archived, pushed: &str| supermorphe::github::RepoInfo {
        description: Some("Patches".into()),
        stars: 12,
        archived,
        pushed_at: Some(pushed.into()),
    };
    let refresh = format!("/api/sources/{id}/refresh");
    let set = |i| t.github.repos.lock().unwrap().insert("a/b".into(), i);

    set(info(false, "2999-01-01T00:00:00Z"));
    let r = t.call("POST", &refresh, None, Some(&c)).await;
    assert_eq!(r.body["warning"], Value::Null);
    assert_eq!(r.body["description"], "Patches");
    assert_eq!(r.body["stars"], 12);
    set(info(false, "2020-01-01T00:00:00Z"));
    let r = t.call("POST", &refresh, None, Some(&c)).await;
    assert_eq!(r.body["warning"], "inactive");
    assert_eq!(r.body["last_activity_at"], 1577836800);
    set(info(true, "2999-01-01T00:00:00Z"));
    let r = t.call("POST", &refresh, None, Some(&c)).await;
    assert_eq!(r.body["warning"], "archived");

    t.github.gone.lock().unwrap().push("a/b".into());
    let r = t.call("POST", &refresh, None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY);
    let s = t.call("GET", &format!("/api/sources/{id}"), None, Some(&c)).await;
    assert_eq!(s.body["warning"], "deleted");
    // The downloaded bundle stays usable.
    assert_eq!(s.body["bundle"]["patch_count"], 2);
}

#[tokio::test]
async fn apps_of_a_source_can_be_left_out() {
    let t = spawn().await;
    let c = t.setup().await;
    t.github.publish(
        "a/b",
        "v1",
        false,
        "p.mpp",
        bundle_for("1", &["com.x.one", "com.x.two"]),
    );
    let id = add_source(&t, &c, "a/b").await;
    // Nothing downloaded yet: details say so instead of failing.
    let d = t
        .call("GET", &format!("/api/sources/{id}/details"), None, Some(&c))
        .await;
    assert_eq!(d.status, StatusCode::OK);
    assert_eq!(d.body["apps"], json!([]));
    t.call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;
    let app = t
        .call(
            "POST",
            "/api/apps",
            Some(json!({"package_name": "com.x.two"})),
            Some(&c),
        )
        .await;
    let profile = app.body["profiles"][0]["id"].as_i64().unwrap();
    let selection = format!("/api/profiles/{profile}/selection");
    let s = t.call("GET", &selection, None, Some(&c)).await;
    assert_eq!(s.body["sources"].as_array().unwrap().len(), 1);

    let apps = format!("/api/sources/{id}/apps");
    let bad = json!({"include_new_apps": true, "used": ["com.x.nine"]});
    assert_eq!(
        t.call("PUT", &apps, Some(bad), Some(&c)).await.status,
        StatusCode::BAD_REQUEST
    );
    let only_one = json!({"include_new_apps": false, "used": ["com.x.one"]});
    let d = t.call("PUT", &apps, Some(only_one), Some(&c)).await;
    assert_eq!(d.status, StatusCode::OK, "{:?}", d.body);
    assert_eq!(d.body["universal_patch_count"], 1);
    assert_eq!(d.body["source"]["used_app_count"], 1);
    assert_eq!(d.body["apps"][1]["used"], false);
    assert_eq!(d.body["apps"][1]["app_id"], app.body["id"]);

    // Not offered any more, and gone from the app's builds.
    let available = t.call("GET", "/api/apps/available", None, Some(&c)).await;
    let names: Vec<&str> = available
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["package_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["com.x.one"]);
    let s = t.call("GET", &selection, None, Some(&c)).await;
    assert_eq!(s.body["sources"], json!([]));

    // An app a later release adds follows the switch, and counts as new.
    t.github.publish(
        "a/b",
        "v2",
        false,
        "p.mpp",
        bundle_for("2", &["com.x.one", "com.x.three", "com.x.two"]),
    );
    t.call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
        .await;
    let r = t
        .call("POST", &format!("/api/sources/{id}/apply-update"), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["used_app_count"], 1);
    let d = t
        .call("GET", &format!("/api/sources/{id}/details"), None, Some(&c))
        .await;
    let new: Vec<_> = d.body["apps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["is_new"] == true)
        .map(|a| (a["package_name"].as_str().unwrap(), a["used"].as_bool().unwrap()))
        .collect();
    assert_eq!(new, [("com.x.three", false)]);
}

#[tokio::test]
async fn an_apps_sources_are_ranked_by_what_they_offer() {
    let t = spawn().await;
    let c = t.setup().await;
    for (repo, packages) in [
        ("a/universal", &[][..]),
        ("b/other", &["com.x.one"][..]),
        ("c/match", &["com.x.two"][..]),
    ] {
        t.github.publish(repo, "v1", false, "p.mpp", bundle_for("1", packages));
        let id = add_source(&t, &c, repo).await;
        t.call("POST", &format!("/api/sources/{id}/refresh"), None, Some(&c))
            .await;
    }
    let app = t
        .call(
            "POST",
            "/api/apps",
            Some(json!({"package_name": "com.x.two"})),
            Some(&c),
        )
        .await;
    let r = t
        .call("GET", &format!("/api/apps/{}/sources", app.body["id"]), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    // Both of the middle ones have a universal patch, so they go by name.
    let got: Vec<_> = r
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["repo"].as_str().unwrap(), s["patch_count"].as_u64().unwrap()))
        .collect();
    assert_eq!(
        got,
        [("c/match", 1), ("b/other", 0), ("a/universal", 0), (OFFICIAL_REPO, 0)]
    );
    assert_eq!(r.body[3]["downloaded"], false);
}
