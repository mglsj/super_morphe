//! Signer pinning, app stores, version targeting and automatic builds.

mod common;

use axum::http::StatusCode;
use common::{DEFAULT_SIGNER, TestApp, YOUTUBE, apk, signed_apk, spawn, yt_patch};
use serde_json::{Value, json};
use supermorphe::stores::Store;

const OTHER_SIGNER: &str = "0000000000000000000000000000000000000000000000000000000000000bad";

/// Logged-in app with a pinned official bundle and YouTube added, taking
/// its APKs from `source`.
async fn with_app(patches: Value, source: &str) -> (TestApp, String, i64, i64) {
    let t = spawn().await;
    let c = t.setup().await;
    t.official_bundle(&c, "v1", patches).await;
    let r = t
        .call("POST", "/api/apps", Some(json!({"package_name": YOUTUBE})), Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let app = r.body["id"].as_i64().unwrap();
    let profile = r.body["profiles"][0]["id"].as_i64().unwrap();
    let r = t
        .call(
            "PATCH",
            &format!("/api/apps/{app}"),
            Some(json!({"apk_source": source})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["apk_source"], source);
    (t, c, app, profile)
}

/// Hide ads lists 20.1.0 (stable) and 20.2.0 (experimental).
fn patches() -> Value {
    json!([yt_patch("Hide ads", true, json!([]))])
}

async fn check(t: &TestApp, c: &str) -> Value {
    let r = t.call("POST", "/api/check", None, Some(c)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    r.body
}

fn queued(report: &Value) -> Vec<i64> {
    report["builds_queued"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn the_first_apk_pins_the_apps_signer() {
    let (t, c, app, _) = with_app(patches(), "upload").await;
    let path = format!("/api/apps/{app}/apks");
    let r = t.upload(&path, "a.apk", &apk(YOUTUBE, "20.1.0"), &c).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["origin"], "upload");
    assert_eq!(r.body["signers"], json!([DEFAULT_SIGNER]));
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert_eq!(a.body["signer_sha256"], DEFAULT_SIGNER);

    let r = t
        .upload(&path, "b.apk", &signed_apk(YOUTUBE, "20.2.0", &[OTHER_SIGNER]), &c)
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(
        r.body["error"].as_str().unwrap().contains("different key"),
        "{:?}",
        r.body
    );
    let r = t.upload(&path, "c.apk", &signed_apk(YOUTUBE, "20.2.0", &[]), &c).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "unsigned");

    // A rotated key keeps the old one in its lineage.
    let rotated = signed_apk(YOUTUBE, "20.3.0", &[DEFAULT_SIGNER, OTHER_SIGNER]);
    let r = t.upload(&path, "d.apk", &rotated, &c).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    // Clearing the pin lets the next APK pin its own key.
    let r = t
        .call("DELETE", &format!("/api/apps/{app}/signer"), None, Some(&c))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["signer_sha256"], Value::Null);
    let r = t
        .upload(&path, "e.apk", &signed_apk(YOUTUBE, "20.2.0", &[OTHER_SIGNER]), &c)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert_eq!(a.body["signer_sha256"], OTHER_SIGNER);
}

#[tokio::test]
async fn play_account_setup() {
    let t = spawn().await;
    let c = t.setup().await;
    let s = t.call("GET", "/api/settings", None, Some(&c)).await;
    assert_eq!(s.status, StatusCode::OK);
    assert_eq!(s.body["play"], Value::Null);
    assert!(!s.body["play_devices"].as_array().unwrap().is_empty());
    assert_eq!(s.body["automation"]["check_every_hours"], 6);

    let put = |body: Value| t.call("PUT", "/api/settings/play", Some(body), Some(&c));
    let r = put(json!({"email": "x@example.com", "oauth_token": "nope"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "not an oauth token");
    let r = put(json!({"email": "x@example.com", "oauth_token": "oauth2_4/good", "device": "nokia"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "unknown device");
    let r = put(json!({"email": "x@example.com", "oauth_token": "oauth2_4/used"})).await;
    assert_eq!(r.status, StatusCode::BAD_GATEWAY, "{:?}", r.body);

    let r = put(json!({"email": "x@example.com", "oauth_token": "oauth2_4/good"})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["play"], json!({"email": "x@example.com", "device": "px_9a"}));
    assert!(
        !r.body.to_string().contains("aas-token"),
        "the token stays on the server"
    );

    let r = t.call("POST", "/api/settings/play/token", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(
        r.body,
        json!({"email": "x@example.com", "aas_token": "aas-token", "device": "px_9a"})
    );

    let r = t.call("DELETE", "/api/settings/play", None, Some(&c)).await;
    assert_eq!(r.body["play"], Value::Null);
    let r = t.call("POST", "/api/settings/play/token", None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    let r = t
        .call(
            "PUT",
            "/api/settings/automation",
            Some(json!({"check_every_hours": 1000, "apply_source_updates": true, "auto_build": true})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = t
        .call(
            "PUT",
            "/api/settings/automation",
            Some(json!({"check_every_hours": 0, "apply_source_updates": false, "auto_build": false})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["automation"]["check_every_hours"], 0);

    for (method, path) in [
        ("GET", "/api/settings"),
        ("POST", "/api/check"),
        ("DELETE", "/api/settings/play"),
        ("POST", "/api/settings/play/token"),
    ] {
        assert_eq!(t.call(method, path, None, None).await.status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn checks_download_from_apkpure_and_build_once_per_change() {
    let (t, c, app, profile) = with_app(patches(), "apkpure").await;
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.1.0"));
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.3.0", 300, apk(YOUTUBE, "20.3.0"));

    let report = check(&t, &c).await;
    assert_eq!(report["apps_checked"], 1);
    assert_eq!(report["errors"], json!([]), "{report:?}");
    let ids = queued(&report);
    assert_eq!(ids.len(), 1);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "succeeded", "{b:?}");
    assert_eq!(b["trigger"], "auto");
    assert_eq!(b["profile_id"], profile);
    assert_eq!(b["app_version"], "20.1.0");
    assert_eq!(b["target_version"], "20.1.0");
    assert_eq!(
        *t.stores.downloads.lock().unwrap(),
        [(Store::Apkpure, "20.1.0".to_string())]
    );

    let apks = t.call("GET", &format!("/api/apps/{app}/apks"), None, Some(&c)).await;
    assert_eq!(apks.body[0]["origin"], "apkpure");
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert_eq!(
        a.body["signer_sha256"], DEFAULT_SIGNER,
        "the download pinned the signer"
    );
    assert_eq!(a.body["check_error"], Value::Null);
    assert!(a.body["checked_at"].is_i64());

    let v = t
        .call("GET", &format!("/api/apps/{app}/versions"), None, Some(&c))
        .await;
    assert_eq!(v.status, StatusCode::OK);
    let versions = v.body["versions"].as_array().unwrap();
    let names: Vec<&str> = versions.iter().map(|v| v["version"].as_str().unwrap()).collect();
    assert_eq!(names, ["20.3.0", "20.2.0", "20.1.0"]);
    assert_eq!(versions[0]["patch_count"], 0);
    assert_eq!(versions[0]["stores"], json!(["apkpure"]));
    assert_eq!(versions[1]["experimental"], true);
    assert_eq!(versions[2]["recommended"], true);
    assert_eq!(versions[2]["stored"], true);

    // Nothing changed: nothing to build.
    assert_eq!(queued(&check(&t, &c).await), Vec::<i64>::new());

    // A new bundle release is applied and rebuilt from the stored APK.
    t.github.publish(
        common::OFFICIAL_REPO,
        "v2",
        false,
        "p.mpp",
        common::bundle_with("v2", Some(common::OFFICIAL_SIGNER), patches()),
    );
    let report = check(&t, &c).await;
    assert_eq!(report["sources_updated"], json!(["Morphe v2"]), "{report:?}");
    let ids = queued(&report);
    assert_eq!(ids.len(), 1);
    assert_eq!(t.wait_build(ids[0], &c).await["status"], "succeeded");
    assert_eq!(t.stores.downloads.lock().unwrap().len(), 1, "no second download");

    let last = t.call("GET", "/api/settings", None, Some(&c)).await;
    assert_eq!(last.body["last_check"]["builds_queued"], json!(ids));
}

#[tokio::test]
async fn the_target_falls_back_to_a_version_that_can_be_had() {
    // 20.2.0 has both patches, so it is recommended; 20.1.0 has one.
    let two = json!([
        {"version": "20.2.0", "versionCodes": null, "isExperimental": false, "minSdk": 26, "description": null},
        {"version": "20.1.0", "versionCodes": null, "isExperimental": false, "minSdk": 26, "description": null}
    ]);
    let mut a = yt_patch("A", true, json!([]));
    a["compatiblePackages"][0]["targets"] = two;
    let mut b = yt_patch("B", true, json!([]));
    b["compatiblePackages"][0]["targets"] = json!([{"version": "20.2.0", "versionCodes": null, "isExperimental": false, "minSdk": 26, "description": null}]);
    let (t, c, _, profile) = with_app(json!([a, b]), "apkpure").await;
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.1.0"));

    let ids = queued(&check(&t, &c).await);
    assert_eq!(ids.len(), 1);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "succeeded", "{b:?}");
    assert_eq!(b["app_version"], "20.1.0");
    assert_eq!(b["plan"]["skipped"], json!(["B"]));
    let sel = t
        .call("GET", &format!("/api/profiles/{profile}/selection"), None, Some(&c))
        .await;
    assert_eq!(sel.body["recommended_version"], "20.2.0");
    assert_eq!(sel.body["target_version"], "20.1.0");

    // Once the recommended version appears, it is built.
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.2.0", 200, apk(YOUTUBE, "20.2.0"));
    let ids = queued(&check(&t, &c).await);
    assert_eq!(ids.len(), 1);
    assert_eq!(t.wait_build(ids[0], &c).await["app_version"], "20.2.0");
}

#[tokio::test]
async fn failed_automatic_builds_wait_for_a_change() {
    let (t, c, _, _) = with_app(patches(), "apkpure").await;
    let broken = json!({"packageName": YOUTUBE, "versionName": "20.1.0", "fail": "boom"});
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, broken.to_string().into_bytes());
    let ids = queued(&check(&t, &c).await);
    assert_eq!(t.wait_build(ids[0], &c).await["status"], "failed");
    assert_eq!(queued(&check(&t, &c).await), Vec::<i64>::new());
}

#[tokio::test]
async fn downloads_must_carry_the_pinned_signer() {
    let (t, c, app, _) = with_app(patches(), "apkpure").await;
    let r = t
        .upload(&format!("/api/apps/{app}/apks"), "old.apk", &apk(YOUTUBE, "19.0.0"), &c)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    t.stores.offer(
        Store::Apkpure,
        YOUTUBE,
        "20.1.0",
        100,
        signed_apk(YOUTUBE, "20.1.0", &[OTHER_SIGNER]),
    );
    let ids = queued(&check(&t, &c).await);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "failed");
    assert!(b["error"].as_str().unwrap().contains("different key"), "{b:?}");
    // No usable APK: the UI offers a mirror link for the version.
    assert_eq!(b["missing_apk"], "20.1.0");
}

#[tokio::test]
async fn play_needs_an_account_and_auto_falls_back_to_apkpure() {
    let (t, c, app, _) = with_app(patches(), "play").await;
    t.stores
        .offer(Store::Play, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.1.0"));

    let report = check(&t, &c).await;
    assert!(
        report["errors"][0].as_str().unwrap().contains("no Google Play account"),
        "{report:?}"
    );
    assert_eq!(queued(&report), Vec::<i64>::new());
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert!(a.body["check_error"].as_str().unwrap().contains("Google Play"));

    let r = t
        .call(
            "PUT",
            "/api/settings/play",
            Some(json!({"email": "x@example.com", "oauth_token": "oauth2_4/good"})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t.call("POST", &format!("/api/apps/{app}/check"), None, Some(&c)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["check_error"], Value::Null);
    let report = check(&t, &c).await;
    let ids = queued(&report);
    assert_eq!(t.wait_build(ids[0], &c).await["status"], "succeeded");
    assert_eq!(
        *t.stores.downloads.lock().unwrap(),
        [(Store::Play, "20.1.0".to_string())]
    );

    // Auto: Play no longer has 20.1.0 (only its latest), APKPure does.
    let (t, c, _, _) = with_app(patches(), "auto").await;
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.1.0"));
    t.stores
        .offer(Store::Play, YOUTUBE, "20.9.0", 900, apk(YOUTUBE, "20.9.0"));
    let report = check(&t, &c).await;
    assert_eq!(report["errors"], json!([]), "no account is fine with auto: {report:?}");
    let ids = queued(&report);
    assert_eq!(t.wait_build(ids[0], &c).await["status"], "succeeded");
    assert_eq!(
        *t.stores.downloads.lock().unwrap(),
        [(Store::Apkpure, "20.1.0".to_string())]
    );
}

#[tokio::test]
async fn automation_settings_are_honoured() {
    let (t, c, app, _) = with_app(patches(), "upload").await;
    let r = t
        .upload(&format!("/api/apps/{app}/apks"), "a.apk", &apk(YOUTUBE, "20.1.0"), &c)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t
        .call(
            "PUT",
            "/api/settings/automation",
            Some(json!({"check_every_hours": 6, "apply_source_updates": false, "auto_build": false})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    t.github.publish(
        common::OFFICIAL_REPO,
        "v2",
        false,
        "p.mpp",
        common::bundle_with("v2", Some(common::OFFICIAL_SIGNER), patches()),
    );
    let report = check(&t, &c).await;
    assert_eq!(report["apps_checked"], 0, "upload-only apps aren't looked up");
    assert_eq!(report["updates_available"], json!(["Morphe v2"]));
    assert_eq!(report["sources_updated"], json!([]));
    assert_eq!(queued(&report), Vec::<i64>::new());

    // With builds on, an upload-only app is built from its upload.
    let r = t
        .call(
            "PUT",
            "/api/settings/automation",
            Some(json!({"check_every_hours": 6, "apply_source_updates": false, "auto_build": true})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let ids = queued(&check(&t, &c).await);
    assert_eq!(t.wait_build(ids[0], &c).await["status"], "succeeded");
}

/// [`patches`], naming the certificate YouTube's genuine APKs carry.
fn patches_expecting(signer: &str) -> Value {
    let mut p = patches();
    p[0]["compatiblePackages"][0]["signatures"] = json!([signer]);
    p
}

#[tokio::test]
async fn the_first_apk_must_carry_a_key_the_patches_expect() {
    let (t, c, app, _) = with_app(patches_expecting(DEFAULT_SIGNER), "upload").await;
    let path = format!("/api/apps/{app}/apks");
    let r = t
        .upload(&path, "fake.apk", &signed_apk(YOUTUBE, "20.1.0", &[OTHER_SIGNER]), &c)
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(
        r.body["error"].as_str().unwrap().contains("don't expect"),
        "{:?}",
        r.body
    );
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert_eq!(a.body["signer_sha256"], Value::Null);

    let r = t.upload(&path, "real.apk", &apk(YOUTUBE, "20.1.0"), &c).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[tokio::test]
async fn a_refused_play_file_falls_back_to_apkpure() {
    let (t, c, app, _) = with_app(patches_expecting(DEFAULT_SIGNER), "auto").await;
    let r = t
        .call(
            "PUT",
            "/api/settings/play",
            Some(json!({"email": "x@example.com", "oauth_token": "oauth2_4/good"})),
            Some(&c),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    t.stores.offer(
        Store::Play,
        YOUTUBE,
        "20.1.0",
        100,
        signed_apk(YOUTUBE, "20.1.0", &[OTHER_SIGNER]),
    );
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.1.0"));

    let ids = queued(&check(&t, &c).await);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "succeeded", "{b:?}");
    assert_eq!(
        *t.stores.downloads.lock().unwrap(),
        vec![
            (Store::Play, "20.1.0".to_string()),
            (Store::Apkpure, "20.1.0".to_string())
        ]
    );
    let r = t.call("GET", &format!("/api/apps/{app}/apks"), None, Some(&c)).await;
    assert_eq!(r.body.as_array().unwrap().len(), 1, "{:?}", r.body);
    assert_eq!(r.body[0]["origin"], "apkpure");
}

#[tokio::test]
async fn builds_that_got_no_apk_are_retried() {
    let (t, c, app, _) = with_app(patches(), "apkpure").await;
    // The store's file isn't the version it claims.
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 100, apk(YOUTUBE, "20.0.9"));
    let ids = queued(&check(&t, &c).await);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "failed");
    assert!(b["error"].as_str().unwrap().contains("not 20.1.0"), "{b:?}");
    // Refused before anything was kept or pinned.
    let r = t.call("GET", &format!("/api/apps/{app}/apks"), None, Some(&c)).await;
    assert_eq!(r.body, json!([]));
    let a = t.call("GET", &format!("/api/apps/{app}"), None, Some(&c)).await;
    assert_eq!(a.body["signer_sha256"], Value::Null);

    assert_eq!(queued(&check(&t, &c).await).len(), 1);
}

#[tokio::test]
async fn pinned_arm_builds_share_a_version_and_retry_independently() {
    let mut patches = patches();
    patches[0]["compatiblePackages"][0]["targets"][0]["versionCodes"] =
        json!({"ARM64_V8A":708120120,"ARMEABI_V7A":708120119});
    let (t, c, _, profile) = with_app(patches, "apkpure").await;
    let offer = |code: i64, abi: &str| {
        let bytes = json!({"packageName":YOUTUBE,"versionName":"20.1.0","versionCode":code,"abi":abi});
        t.stores.offer(
            Store::Apkpure,
            YOUTUBE,
            "20.1.0",
            code,
            serde_json::to_vec(&bytes).unwrap(),
        );
    };
    offer(708120120, "arm64-v8a");
    offer(708120118, "universal");
    let ids = queued(&check(&t, &c).await);
    // Only the build that can be had: a 32-bit one would fail every check.
    assert_eq!(ids.len(), 1);
    let arm64 = t.wait_build(ids[0], &c).await;
    assert_eq!(arm64["status"], "succeeded", "{arm64}");
    assert_eq!(arm64["plan"]["abis"], json!(["arm64-v8a"]));
    offer(708120119, "armeabi-v7a");
    let ids = queued(&check(&t, &c).await);
    assert_eq!(ids.len(), 1);
    let arm = t.wait_build(ids[0], &c).await;
    assert_eq!(arm["status"], "succeeded", "{arm}");
    assert_eq!(arm["plan"]["abis"], json!(["armeabi-v7a"]));
    assert!(arm["plan"]["architecture_warning"].is_null());
    assert!(queued(&check(&t, &c).await).is_empty());
    let manual = t
        .call(
            "POST",
            &format!("/api/profiles/{profile}/build"),
            Some(json!({})),
            Some(&c),
        )
        .await;
    let last = t.wait_build(manual.body["id"].as_i64().unwrap(), &c).await;
    assert_eq!(last["status"], "succeeded", "{last}");
    assert_eq!(t.stores.downloads.lock().unwrap().len(), 2);
    let (_, _, bytes) = t.get_raw("/repo/index-v1.json").await;
    let index: Value = serde_json::from_slice(&bytes).unwrap();
    let apks = &index["packages"][YOUTUBE];
    assert_eq!(apks[0]["nativecode"], json!(["arm64-v8a"]), "{apks}");
    assert_eq!(apks[1]["nativecode"], json!(["armeabi-v7a"]));
}

#[tokio::test]
async fn a_store_download_with_only_armv7_warns_on_the_default_profile() {
    let (t, c, _, _) = with_app(patches(), "apkpure").await;
    let v7 = json!({"packageName":YOUTUBE,"versionName":"20.1.0","versionCode":123,"abi":"armeabi-v7a"});
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 123, serde_json::to_vec(&v7).unwrap());
    let ids = queued(&check(&t, &c).await);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "succeeded", "{b}");
    assert!(
        b["plan"]["architecture_warning"]
            .as_str()
            .unwrap()
            .contains("armeabi-v7a")
    );
    let log = supermorphe::builds::log(&t.state, ids[0]).await.unwrap();
    assert!(log.iter().any(|line| line.contains("Warning: ARM64")));
}

fn pinned_patches(codes: Value) -> Value {
    let mut patches = patches();
    for p in patches.as_array_mut().unwrap() {
        if let Some(targets) = p["compatiblePackages"][0]["targets"].as_array_mut() {
            for t in targets {
                t["versionCodes"] = codes[t["version"].as_str().unwrap()].clone();
            }
        }
    }
    patches
}

fn build_of(version: &str, code: i64) -> Vec<u8> {
    serde_json::to_vec(&json!({"packageName": YOUTUBE, "versionName": version, "versionCode": code})).unwrap()
}

#[tokio::test]
async fn downloads_the_pinned_build_of_several_with_one_version_name() {
    // The same code for every architecture, which needs no split build.
    let pins = json!({"20.1.0": {"ARM64_V8A": 7, "ARMEABI_V7A": 7}});
    let (t, c, _, _) = with_app(pinned_patches(pins), "apkpure").await;
    for code in [7, 6, 9] {
        t.stores
            .offer(Store::Apkpure, YOUTUBE, "20.1.0", code, build_of("20.1.0", code));
    }
    let ids = queued(&check(&t, &c).await);
    assert_eq!(ids.len(), 1);
    let b = t.wait_build(ids[0], &c).await;
    assert_eq!(b["status"], "succeeded", "{b}");
    let code: i64 = sqlx::query_scalar("SELECT version_code FROM apk_file WHERE id = ?")
        .bind(b["apk_file_id"].as_i64().unwrap())
        .fetch_one(&t.state.db)
        .await
        .unwrap();
    assert_eq!(code, 7);
    assert!(queued(&check(&t, &c).await).is_empty());
}

#[tokio::test]
async fn a_wrong_stored_build_is_replaced_from_the_store() {
    let pins = json!({"20.1.0": {"ARM64_V8A": 7}});
    let (t, c, app, profile) = with_app(pinned_patches(pins), "apkpure").await;
    let up = t
        .upload(
            &format!("/api/apps/{app}/apks"),
            "wrong.apk",
            &build_of("20.1.0", 9),
            &c,
        )
        .await;
    assert_eq!(up.status, StatusCode::OK, "{:?}", up.body);
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 7, build_of("20.1.0", 7));
    // A manual build, before any check has listed what the store offers.
    let queued = t
        .call(
            "POST",
            &format!("/api/profiles/{profile}/build"),
            Some(json!({})),
            Some(&c),
        )
        .await;
    let b = t.wait_build(queued.body["id"].as_i64().unwrap(), &c).await;
    assert_eq!(b["status"], "succeeded", "{b}");
    assert_ne!(b["apk_file_id"], up.body["id"]);
}

#[tokio::test]
async fn an_unlisted_build_is_asked_for_and_the_error_names_what_there_is() {
    let pins = json!({"20.1.0": {"ARM64_V8A": 7}});
    let (t, c, _, profile) = with_app(pinned_patches(pins), "apkpure").await;
    t.stores
        .offer(Store::Apkpure, YOUTUBE, "20.1.0", 9, build_of("20.1.0", 9));
    // Nothing that would be bound to fail is queued on its own.
    assert!(queued(&check(&t, &c).await).is_empty());
    let run = t
        .call(
            "POST",
            &format!("/api/profiles/{profile}/build"),
            Some(json!({})),
            Some(&c),
        )
        .await;
    let b = t.wait_build(run.body["id"].as_i64().unwrap(), &c).await;
    assert_eq!(b["missing_apk"], "20.1.0", "{b}");
    let error = b["error"].as_str().unwrap();
    assert!(error.contains("version code 7 (arm64-v8a)"), "{error}");
    assert!(error.contains("list 20.1.0 with version code 9"), "{error}");
    // The wrong build was never downloaded.
    assert!(t.stores.downloads.lock().unwrap().is_empty());
}
