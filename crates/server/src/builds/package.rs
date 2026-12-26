//! Whether a build will install as a different app than the last one did.
//! Android tells apps apart by package name, and a patch can change it. The
//! name is only certain once the APK is made, so before that it is worked out
//! from the patches that are known to change it.

use std::collections::BTreeSet;

use serde::Serialize;
use sqlx::SqlitePool;
use ts_rs::TS;

use super::{
    BuildPlan, BuildStatus,
    plan::{PlannedPatch, SourcePatches, VersionRules, plan},
};
use crate::{error::ApiResult, morphe::BuiltApk, selection::ProfileSelection};

/// The next build won't update the app the last one installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PackageChange {
    /// What the last build installs as.
    pub current: String,
    /// What the next one should install as; absent when only trying tells.
    pub expected: Option<String>,
}

/// A patch that can change the package name, and the name it is set to.
type Renamer<'a> = (i64, &'a str, Option<&'a str>);

fn renamers(patches: &[PlannedPatch]) -> BTreeSet<Renamer<'_>> {
    patches
        .iter()
        .filter_map(|p| {
            let set_to = p
                .options
                .iter()
                .filter(|(key, _)| {
                    let key: String = key.chars().filter(char::is_ascii_alphanumeric).collect();
                    key.to_ascii_lowercase().ends_with("packagename")
                })
                .find_map(|(_, value)| value.as_str().filter(|v| is_package(v)));
            let name = p.name.to_ascii_lowercase();
            let known = ["gmscore", "microg", "clone", "package name"]
                .iter()
                .any(|word| name.contains(word));
            (known || set_to.is_some()).then_some((p.source_id, p.name.as_str(), set_to))
        })
        .collect()
}

/// `com.example.app`: at least two parts, each starting with a letter.
fn is_package(s: &str) -> bool {
    s.contains('.')
        && s.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Compares the last build, which installs as `current`, with the next one.
fn change(original: &str, current: &str, last: &[PlannedPatch], next: &[PlannedPatch]) -> Option<PackageChange> {
    let next = renamers(next);
    if next == renamers(last) {
        return None;
    }
    let set_to: BTreeSet<&str> = next.iter().filter_map(|r| r.2).collect();
    let expected = match (next.len(), set_to.len()) {
        (0, _) => Some(original),
        (_, 1) => set_to.first().copied(),
        _ => None,
    };
    (expected != Some(current)).then(|| PackageChange {
        current: current.into(),
        expected: expected.map(Into::into),
    })
}

/// What the profile's builds install as, newest first, with their plans.
async fn built(db: &SqlitePool, profile_id: i64, limit: i64) -> ApiResult<Vec<(String, Option<BuildPlan>)>> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT built_apk, plan FROM build WHERE profile_id = ? AND status = ? AND built_apk IS NOT NULL
         ORDER BY id DESC LIMIT ?",
    )
    .bind(profile_id)
    .bind(BuildStatus::Succeeded)
    .bind(limit)
    .fetch_all(db)
    .await?;
    // A record that can't be read is only a warning less.
    Ok(rows
        .into_iter()
        .filter_map(|(apk, plan)| {
            let apk: BuiltApk = serde_json::from_str(&apk).ok()?;
            Some((apk.package_name, plan.and_then(|p| serde_json::from_str(&p).ok())))
        })
        .collect())
}

/// Whether the profile's next build is likely to install as another app.
pub async fn next_change(db: &SqlitePool, sel: &ProfileSelection) -> ApiResult<Option<PackageChange>> {
    let Some((current, Some(last))) = built(db, sel.profile.id, 1).await?.into_iter().next() else {
        return Ok(None);
    };
    let sources: Vec<SourcePatches> = sel
        .sources
        .iter()
        .map(|s| SourcePatches {
            source_id: s.source_id,
            patches: &s.resolved.patches,
        })
        .collect();
    let rules = VersionRules {
        // Without a version, count every selected patch.
        force: sel.profile.allow_force || sel.target_version.is_none(),
        allow_experimental: sel.profile.allow_experimental,
    };
    let version = sel.target_version.as_deref().unwrap_or_default();
    let next = plan(&sources, &sel.app.package_name, version, None, rules).enabled;
    if next.is_empty() {
        return Ok(None);
    }
    Ok(change(&sel.app.package_name, &current, &last.patches, &next))
}

/// The package names of the build before the last one and of the last one,
/// when they differ.
pub async fn last_change(db: &SqlitePool, profile_id: i64) -> ApiResult<Option<(String, String)>> {
    let mut builds = built(db, profile_id, 2).await?.into_iter().map(|b| b.0);
    Ok(match (builds.next(), builds.next()) {
        (Some(new), Some(old)) if new != old => Some((old, new)),
        _ => None,
    })
}

/// What a build that now installs as `new` means for phones that have `old`.
pub fn explain(old: &str, new: &str, original: &str) -> String {
    let clash = if new == original {
        " It can't be installed while the original app is on the phone."
    } else {
        ""
    };
    format!("Installs as {new}, not {old}, so phones get a separate app instead of an update.{clash}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const STOCK: &str = "com.google.android.apps.photos";
    const RENAMED: &str = "app.morphe.android.apps.photos";

    fn patch(source_id: i64, name: &str, options: Value) -> PlannedPatch {
        PlannedPatch {
            source_id,
            name: name.into(),
            options: options.as_object().unwrap().clone(),
        }
    }

    fn expect(change: Option<PackageChange>) -> Option<Option<String>> {
        change.map(|c| c.expected)
    }

    #[test]
    fn compares_only_the_patches_that_rename() {
        let gms = patch(4, "GmsCore support", json!({"package-name": RENAMED}));
        let last = [gms.clone(), patch(4, "Dark theme", json!({}))];
        // Other patches come and go.
        let next = [gms.clone(), patch(4, "Hide ads", json!({}))];
        assert_eq!(change(STOCK, RENAMED, &last, &next), None);
        // The renaming patch is gone.
        assert_eq!(
            expect(change(STOCK, RENAMED, &last, &next[1..])),
            Some(Some(STOCK.into()))
        );
        // Another name is chosen.
        let other = patch(4, "GmsCore support", json!({"package-name": "app.other.photos"}));
        assert_eq!(
            expect(change(STOCK, RENAMED, &last, &[other])),
            Some(Some("app.other.photos".into()))
        );
    }

    #[test]
    fn another_sources_patch_may_name_it_differently() {
        let last = [patch(4, "GmsCore support", json!({"package-name": RENAMED}))];
        let gms = patch(
            7,
            "GmsCore / MicroG-RE support",
            json!({"microgVariant": "app.revanced.android.gms"}),
        );
        assert_eq!(
            expect(change(STOCK, RENAMED, &last, std::slice::from_ref(&gms))),
            Some(None)
        );
        // A patch that sets the old name keeps updates working.
        let clone = patch(7, "Install beside stock (Clone)", json!({"clonePackageName": RENAMED}));
        assert_eq!(change(STOCK, RENAMED, &last, &[gms.clone(), clone.clone()]), None);
        // And coming from a build that kept the original name, it is a change.
        assert_eq!(
            expect(change(STOCK, STOCK, std::slice::from_ref(&gms), &[gms.clone(), clone])),
            Some(Some(RENAMED.into()))
        );
    }

    #[test]
    fn options_that_name_other_packages_do_not_count() {
        let installer = patch(
            1,
            "Change installer source",
            json!({"packageInstallerName": "com.android.vending"}),
        );
        assert_eq!(change(STOCK, STOCK, &[], &[installer]), None);
        // A placeholder isn't a name: what it becomes is up to the patch.
        let clone = patch(1, "Clone app", json!({"packageName": "Default"}));
        assert_eq!(expect(change(STOCK, STOCK, &[], &[clone])), Some(None));
        assert!(is_package("a.b_c.d1"));
        assert!(!is_package("a..b") && !is_package("Default") && !is_package("1.2"));
    }
}
