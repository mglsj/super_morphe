//! Turns a profile's resolved selection into what morphe-desktop runs:
//! which patches are on, their option values, and the options file.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::{
    metadata::{OptionKind, PatchInfo},
    profiles::{Abi, ProfileView},
    selection::{
        SourceSelection,
        rules::{PatchState, marker_id, referenced_files},
    },
    stores::same_code,
};

/// Patches of one source, as the selection resolved them.
pub struct SourcePatches<'a> {
    pub source_id: i64,
    pub patches: &'a [PatchState],
}

/// One patch that will be applied.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlannedPatch {
    pub source_id: i64,
    pub name: String,
    /// Every option value, defaults included.
    #[ts(type = "Record<string, unknown>")]
    pub options: Map<String, Value>,
}

/// How an uploaded file reaches morphe-desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileUse {
    /// Passed as the file.
    File,
    /// A .zip unpacked into a directory, passed as the directory.
    Folder,
}

/// The profile settings that decide which versions a patch is applied to.
#[derive(Debug, Clone, Copy, Default)]
pub struct VersionRules {
    /// Apply patches whatever versions they list (`--force`).
    pub force: bool,
    /// Count versions a patch lists as experimental.
    pub allow_experimental: bool,
}

#[derive(Debug, Default)]
pub struct Planned {
    pub enabled: Vec<PlannedPatch>,
    /// Selected, but not made for this version of the app.
    pub skipped: Vec<String>,
    /// Selected, but this version is only experimental for them and the
    /// profile doesn't allow that.
    pub skipped_experimental: Vec<String>,
    /// Selected and made for this version, but for other builds of it: the
    /// bundle pins version codes and the APK has none of them.
    pub wrong_build: Vec<String>,
    /// The version codes those patches want, by ABI (`ARM64_V8A` ...).
    pub wanted_codes: BTreeMap<String, i64>,
    /// Selected and applicable, but a required option has no value.
    pub missing_required: Vec<String>,
    /// Uploaded files the options use, by id.
    pub files: BTreeMap<i64, FileUse>,
}

/// Whether a patch applies to `version` of `package`.
#[derive(Debug, PartialEq, Eq)]
enum Fit {
    Yes,
    Experimental,
    No,
    /// Made for this version name, but pinned to other version codes, the
    /// codes morphe-desktop checks too (one version name can have several builds).
    WrongBuild(BTreeMap<String, i64>),
}

/// Like Morphe's own check: the patch applies if *any* of its targets
/// takes the APK, and a target takes any of its codes whatever the ABI.
fn fit(p: &PatchInfo, package: &str, version: &str, version_code: Option<i64>) -> Fit {
    let mut named = p
        .compatible_packages
        .iter()
        .flatten()
        .filter(|c| c.package_name.as_deref().is_none_or(|n| n == package))
        .peekable();
    if named.peek().is_none() {
        return Fit::Yes;
    }
    let mut experimental = false;
    let mut other_codes = BTreeMap::new();
    for c in named {
        let Some(targets) = &c.targets else { return Fit::Yes };
        // A target without a version means every version.
        for t in targets
            .iter()
            .filter(|t| t.version.as_deref().is_none_or(|v| v == version))
        {
            match (&t.version_codes, version_code) {
                (Some(codes), Some(code)) if !codes.is_empty() && !codes.values().any(|c| same_code(*c, code)) => {
                    other_codes.extend(codes.clone());
                }
                _ if t.is_experimental => experimental = true,
                _ => return Fit::Yes,
            }
        }
    }
    if experimental {
        Fit::Experimental
    } else if !other_codes.is_empty() {
        Fit::WrongBuild(other_codes)
    } else {
        Fit::No
    }
}

pub fn plan(
    sources: &[SourcePatches],
    package: &str,
    version: &str,
    version_code: Option<i64>,
    rules: VersionRules,
) -> Planned {
    let mut out = Planned::default();
    for s in sources {
        for p in s.patches.iter().filter(|p| p.selected) {
            if !rules.force {
                match fit(&p.info, package, version, version_code) {
                    Fit::Yes => {}
                    Fit::Experimental if rules.allow_experimental => {}
                    Fit::Experimental => {
                        out.skipped_experimental.push(p.info.name.clone());
                        continue;
                    }
                    Fit::No => {
                        out.skipped.push(p.info.name.clone());
                        continue;
                    }
                    Fit::WrongBuild(codes) => {
                        out.wrong_build.push(p.info.name.clone());
                        out.wanted_codes.extend(codes);
                        continue;
                    }
                }
            }
            let mut options = Map::new();
            for (decl, state) in p.info.options.iter().zip(&p.options) {
                let empty = state.value.is_null() || state.value.as_str().is_some_and(|s| s.trim().is_empty());
                if decl.required && empty && !out.missing_required.contains(&p.info.name) {
                    out.missing_required.push(p.info.name.clone());
                }
                let used = if decl.kind == Some(OptionKind::Folder) {
                    FileUse::Folder
                } else {
                    FileUse::File
                };
                for id in referenced_files(&state.value) {
                    out.files.insert(id, used);
                }
                options.insert(state.key.clone(), state.value.clone());
            }
            out.enabled.push(PlannedPatch {
                source_id: s.source_id,
                name: p.info.name.clone(),
                options,
            });
        }
    }
    out
}

/// Which builds of one version (by version code) the selected patches made
/// for the app accept. Empty when none of them pins a code.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// Per architecture, the codes pinned for it: those most patches accept first.
    by_abi: BTreeMap<Abi, Vec<i64>>,
    /// The architecture a single build is made for.
    main: Option<Abi>,
    /// At least half of the patches need one of these builds, so another
    /// build of the version isn't worth patching.
    pub strict: bool,
    /// The bundles pin different ARM builds, so each gets its own APK.
    split: bool,
    abis: Vec<Abi>,
}

impl Wanted {
    pub fn of(sources: &[SourceSelection], package: &str, profile: &ProfileView, version: Option<&str>) -> Self {
        let Some(version) = version else { return Self::default() };
        let (mut pinned, mut any) = (0, 0);
        let mut score: BTreeMap<i64, usize> = BTreeMap::new();
        let mut codes: BTreeMap<Abi, BTreeSet<i64>> = BTreeMap::new();
        for p in sources.iter().flat_map(|s| &s.resolved.patches).filter(|p| p.selected) {
            let targets: Vec<_> = p
                .info
                .compatible_packages
                .iter()
                .flatten()
                .filter(|c| c.package_name.as_deref() == Some(package))
                .flat_map(|c| c.targets.iter().flatten())
                .filter(|t| t.version.as_deref().is_none_or(|v| v == version))
                .filter(|t| profile.allow_experimental || !t.is_experimental)
                .collect();
            if targets.is_empty() {
                continue;
            }
            if targets
                .iter()
                .any(|t| t.version_codes.as_ref().is_none_or(BTreeMap::is_empty))
            {
                any += 1;
                continue;
            }
            pinned += 1;
            let mut accepts = BTreeSet::new();
            for (key, &code) in targets.iter().flat_map(|t| t.version_codes.iter().flatten()) {
                accepts.insert(code);
                if let Some(abi) = Abi::from_key(key) {
                    codes.entry(abi).or_default().insert(code);
                }
            }
            for code in accepts {
                *score.entry(code).or_default() += 1;
            }
        }
        let by_abi: BTreeMap<Abi, Vec<i64>> = codes
            .into_iter()
            .map(|(abi, codes)| {
                let mut codes: Vec<i64> = codes.into_iter().collect();
                // Most patches first; the newer build on a tie.
                codes.sort_by_key(|c| std::cmp::Reverse((score[c], *c)));
                (abi, codes)
            })
            .collect();
        // Phones first (`Abi::ALL` is in that order). A bundle that pins only
        // architectures the profile turned off still names the right build.
        let main = Abi::ALL
            .into_iter()
            .filter(|a| by_abi.contains_key(a))
            .min_by_key(|a| !profile.abis.contains(a));
        let first = |abi| by_abi.get(&abi).and_then(|c| c.first());
        Self {
            main,
            strict: pinned > 0 && pinned >= any && !profile.allow_force,
            split: pinned > 0
                && pinned >= any
                && matches!((first(Abi::Arm64V8a), first(Abi::ArmeabiV7a)), (Some(a), Some(b)) if a != b),
            by_abi,
            abis: profile.abis.clone(),
        }
    }

    /// Codes a single build can use, best first.
    pub fn codes(&self) -> &[i64] {
        self.main.map_or(&[], |abi| &self.by_abi[&abi])
    }

    /// The architecture [`codes`](Self::codes) are pinned for.
    pub fn abi(&self) -> Option<&'static str> {
        self.main.map(Abi::as_str)
    }

    /// Every pinned code, whatever the architecture.
    pub fn accepts(&self, code: i64) -> bool {
        self.by_abi.values().flatten().any(|c| same_code(*c, code))
    }

    /// One build per ARM architecture the profile keeps, when the bundles
    /// pin different ones. 32-bit first, so the 64-bit build gets the higher
    /// update code.
    pub fn variants(&self) -> Vec<(&'static str, i64)> {
        if !self.split {
            return vec![];
        }
        [Abi::ArmeabiV7a, Abi::Arm64V8a]
            .into_iter()
            .filter(|abi| self.abis.contains(abi))
            .map(|abi| (abi.as_str(), self.by_abi[&abi][0]))
            .collect()
    }

    /// `version code 707827137 (arm64-v8a) or 707827136 (armeabi-v7a)`.
    pub fn describe(&self) -> String {
        describe_codes(
            self.by_abi
                .iter()
                .filter(|(abi, _)| self.abis.contains(abi) || self.main == Some(**abi))
                .map(|(abi, codes)| (abi.as_str().to_owned(), codes[0])),
        )
    }
}

/// `version codes 7 (arm64-v8a) or 6 (armeabi-v7a)`; architectures that
/// share a code are listed together.
pub fn describe_codes(codes: impl IntoIterator<Item = (String, i64)>) -> String {
    let mut grouped: Vec<(i64, Vec<String>)> = Vec::new();
    for (abi, code) in codes {
        let abi = abi
            .to_ascii_lowercase()
            .replace("armeabi_v7a", "armeabi-v7a")
            .replace("arm64_v8a", "arm64-v8a");
        match grouped.iter_mut().find(|(c, _)| *c == code) {
            Some((_, abis)) => abis.push(abi),
            None => grouped.push((code, vec![abi])),
        }
    }
    let list: Vec<String> = grouped
        .iter()
        .map(|(code, abis)| format!("{code} ({})", abis.join(", ")))
        .collect();
    let plural = if list.len() > 1 { "s" } else { "" };
    format!("version code{plural} {}", list.join(" or "))
}

/// morphe-desktop's options file: one entry covering all bundles of the
/// run, listing every patch so nothing falls back to its default. With a
/// single entry the CLI uses it whatever bundles are passed. Disabled
/// patches list their option defaults, or the CLI warns the file is out of date.
pub fn options_file(
    sources: &[SourcePatches],
    enabled: &[PlannedPatch],
    files: &HashMap<i64, PathBuf>,
) -> anyhow::Result<Value> {
    let mut patches = Map::new();
    for s in sources {
        for p in s.patches {
            // The CLI keys options by name alone. A single enabled entry
            // would also turn on a namesake the user explicitly disabled.
            if patches.contains_key(&p.info.name) && enabled.iter().any(|e| e.name == p.info.name) {
                anyhow::bail!(
                    "several patch sources have the patch '{}'. Use only one of those sources in this profile",
                    p.info.name
                );
            }
            let defaults: Map<String, Value> = p
                .info
                .options
                .iter()
                .map(|o| (o.key.clone(), o.default.clone()))
                .collect();
            patches
                .entry(p.info.name.clone())
                .or_insert_with(|| json!({ "enabled": false, "options": defaults }));
        }
    }
    for p in enabled {
        let options: Map<String, Value> = p
            .options
            .iter()
            .map(|(k, v)| (k.clone(), localise(v.clone(), files)))
            .collect();
        patches.insert(p.name.clone(), json!({ "enabled": true, "options": options }));
    }
    Ok(json!([{ "meta": { "source": "supermorphe" }, "patches": patches }]))
}

/// Replaces file markers with the local paths of the downloaded files.
fn localise(value: Value, files: &HashMap<i64, PathBuf>) -> Value {
    match value {
        Value::String(s) => match marker_id(&s).and_then(|id| files.get(&id)) {
            Some(path) => Value::String(path.to_string_lossy().into_owned()),
            None => Value::String(s),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(|v| localise(v, files)).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::selection::rules::OptionState;

    fn patch(name: &str, selected: bool, versions: Option<&[&str]>, options: Value, values: Value) -> PatchState {
        let info: PatchInfo = serde_json::from_value(json!({
            "name": name, "description": null, "default": true, "category": null,
            "compatiblePackages": versions.map(|v| json!([{"packageName": "a.b", "name": null, "description": null,
                "apkFileType": null, "appIconColor": null, "formFactor": null, "signatures": null,
                // A trailing ! marks an experimental version.
                "targets": v.iter().map(|v| json!({"version": v.trim_end_matches('!'), "versionCodes": null,
                    "isExperimental": v.ends_with('!'), "minSdk": null, "description": null})).collect::<Vec<_>>()}])),
            "dependencies": [], "options": options
        }))
        .unwrap();
        let states = info
            .options
            .iter()
            .map(|o| OptionState {
                key: o.key.clone(),
                value: values[&o.key].clone(),
                changed: false,
                warning: None,
            })
            .collect();
        PatchState {
            info,
            selected,
            is_new: false,
            options: states,
        }
    }

    fn opt(key: &str, kind: Option<&str>, required: bool) -> Value {
        json!({"key": key, "title": null, "description": null, "required": required, "type": "String",
            "default": null, "values": null, "kind": kind})
    }

    #[test]
    fn skips_patches_for_other_versions_unless_forced() {
        let patches = [
            patch("Any", true, None, json!([]), json!({})),
            patch("V1", true, Some(&["1.0"]), json!([]), json!({})),
            patch("Off", false, Some(&["2.0"]), json!([]), json!({})),
        ];
        let sources = [SourcePatches {
            source_id: 1,
            patches: &patches,
        }];
        let p = plan(&sources, "a.b", "2.0", None, VersionRules::default());
        assert_eq!(p.enabled.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Any"]);
        assert_eq!(p.skipped, ["V1"]);
        let forced = plan(
            &sources,
            "a.b",
            "2.0",
            None,
            VersionRules {
                force: true,
                ..Default::default()
            },
        );
        assert_eq!(forced.enabled.len(), 2);
    }

    #[test]
    fn checks_the_version_codes_a_bundle_pins() {
        // Facebook ships several builds as 589.0.0.103.55; the bundle wants two of them.
        let mut pinned = patch("Pinned", true, Some(&["589.0"]), json!([]), json!({}));
        let target = &mut pinned.info.compatible_packages.as_mut().unwrap()[0]
            .targets
            .as_mut()
            .unwrap()[0];
        target.version_codes = Some(
            [
                ("ARM64_V8A".to_string(), 707827137),
                ("ARMEABI_V7A".to_string(), 707827136),
            ]
            .into(),
        );
        let patches = [pinned, patch("Unpinned", true, Some(&["589.0"]), json!([]), json!({}))];
        let sources = [SourcePatches {
            source_id: 1,
            patches: &patches,
        }];

        let other = plan(&sources, "a.b", "589.0", Some(708024872), VersionRules::default());
        assert_eq!(other.wrong_build, ["Pinned"]);
        assert_eq!(other.wanted_codes["ARM64_V8A"], 707827137);
        assert_eq!(
            other.enabled.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["Unpinned"]
        );

        let right = plan(&sources, "a.b", "589.0", Some(707827137), VersionRules::default());
        assert!(right.wrong_build.is_empty());
        assert_eq!(right.enabled.len(), 2);
        // An APK whose code isn't known isn't turned away.
        assert_eq!(
            plan(&sources, "a.b", "589.0", None, VersionRules::default())
                .enabled
                .len(),
            2
        );
        let forced = VersionRules {
            force: true,
            ..Default::default()
        };
        assert_eq!(plan(&sources, "a.b", "589.0", Some(708024872), forced).enabled.len(), 2);
    }

    #[test]
    fn experimental_versions_need_the_profile_setting() {
        let patches = [patch("Exp", true, Some(&["1.0", "2.0!"]), json!([]), json!({}))];
        let sources = [SourcePatches {
            source_id: 1,
            patches: &patches,
        }];
        let p = plan(&sources, "a.b", "2.0", None, VersionRules::default());
        assert!(p.enabled.is_empty());
        assert_eq!(p.skipped_experimental, ["Exp"]);
        let allowed = VersionRules {
            allow_experimental: true,
            ..Default::default()
        };
        assert_eq!(plan(&sources, "a.b", "2.0", None, allowed).enabled.len(), 1);
        assert_eq!(
            plan(&sources, "a.b", "1.0", None, VersionRules::default())
                .enabled
                .len(),
            1
        );
    }

    #[test]
    fn finds_required_options_and_files() {
        let patches = [
            patch(
                "Needs name",
                true,
                None,
                json!([opt("name", None, true)]),
                json!({"name": null}),
            ),
            patch(
                "Icon",
                true,
                None,
                json!([opt("icon", Some("Folder"), false)]),
                json!({"icon": "sm-file:4"}),
            ),
        ];
        let sources = [SourcePatches {
            source_id: 1,
            patches: &patches,
        }];
        let p = plan(&sources, "a.b", "1.0", None, VersionRules::default());
        assert_eq!(p.missing_required, ["Needs name"]);
        assert_eq!(p.files, BTreeMap::from([(4, FileUse::Folder)]));
    }

    #[test]
    fn writes_the_options_file() {
        let patches = [
            patch(
                "On",
                true,
                None,
                json!([opt("icon", Some("Image"), false)]),
                json!({"icon": "sm-file:4"}),
            ),
            patch("Off", false, None, json!([opt("x", None, false)]), json!({"x": "y"})),
        ];
        let sources = [SourcePatches {
            source_id: 1,
            patches: &patches,
        }];
        let p = plan(&sources, "a.b", "1.0", None, VersionRules::default());
        let files = HashMap::from([(4, PathBuf::from("/work/files/4-icon.png"))]);
        let file = options_file(&sources, &p.enabled, &files).unwrap();
        let root = &file[0]["patches"];
        assert_eq!(
            root["On"],
            json!({"enabled": true, "options": {"icon": "/work/files/4-icon.png"}})
        );
        assert_eq!(root["Off"], json!({"enabled": false, "options": {"x": null}}));
        assert_eq!(file.as_array().unwrap().len(), 1);
    }

    /// A selected patch for version 1.0 with these targets' version codes.
    fn pinned(name: &str, targets: Value) -> PatchState {
        let mut p = patch(name, true, Some(&["1.0"]), json!([]), json!({}));
        let targets: Vec<Value> = targets
            .as_array()
            .unwrap()
            .iter()
            .map(|codes| {
                json!({"version": "1.0", "versionCodes": codes, "isExperimental": false, "minSdk": null,
                    "description": null})
            })
            .collect();
        p.info.compatible_packages.as_mut().unwrap()[0].targets = serde_json::from_value(json!(targets)).unwrap();
        p
    }

    fn wanted(patches: Vec<PatchState>, abis: &[Abi]) -> Wanted {
        let sources = [SourceSelection {
            source_id: 1,
            source_name: "S".into(),
            bundle_version: None,
            bundle_sha256: None,
            resolved: crate::selection::rules::Resolved {
                patches,
                ..Default::default()
            },
        }];
        let profile = ProfileView {
            id: 1,
            app_id: 1,
            name: "P".into(),
            enabled: true,
            version_mode: crate::profiles::VersionMode::Recommended,
            pinned_version: None,
            allow_experimental: false,
            allow_force: false,
            abis: abis.to_vec(),
            source_ids: vec![1],
            publish: false,
        };
        Wanted::of(&sources, "a.b", &profile, Some("1.0"))
    }

    #[test]
    fn a_patch_accepts_the_codes_of_any_of_its_targets() {
        let p = pinned("P", json!([{"ARM64_V8A": 5}, {"ARM64_V8A": 7}]));
        assert_eq!(fit(&p.info, "a.b", "1.0", Some(7)), Fit::Yes);
        assert_eq!(fit(&p.info, "a.b", "1.0", Some(5)), Fit::Yes);
        assert!(matches!(fit(&p.info, "a.b", "1.0", Some(6)), Fit::WrongBuild(_)));
        // Only the low half counts: the high one is Android's major version.
        assert_eq!(fit(&p.info, "a.b", "1.0", Some((3 << 32) + 7)), Fit::Yes);
    }

    #[test]
    fn different_arm_pins_make_a_build_each() {
        let pins = json!([{"ARM64_V8A": 12, "ARMEABI_V7A": 11, "X86": 13}]);
        let w = wanted(vec![pinned("P", pins.clone())], &Abi::ALL);
        assert_eq!(w.variants(), [("armeabi-v7a", 11), ("arm64-v8a", 12)]);
        assert_eq!(w.codes(), [12]);
        assert!(w.strict && w.accepts(13) && !w.accepts(14));
        let w = wanted(vec![pinned("P", pins)], &[Abi::Arm64V8a]);
        assert_eq!(w.variants(), [("arm64-v8a", 12)]);
        assert_eq!(w.describe(), "version code 12 (arm64-v8a)");
    }

    #[test]
    fn one_code_for_all_architectures_makes_one_build() {
        let w = wanted(
            vec![pinned("P", json!([{"ARM64_V8A": 7, "ARMEABI_V7A": 7}]))],
            &Abi::ALL,
        );
        assert!(w.variants().is_empty());
        assert_eq!(w.codes(), [7]);
        assert_eq!(w.describe(), "version code 7 (arm64-v8a, armeabi-v7a)");
        // Pinned only for an architecture the profile turned off: still that build.
        let w = wanted(vec![pinned("P", json!([{"X86": 9}]))], &[Abi::Arm64V8a]);
        assert_eq!((w.codes(), w.abi()), (&[9][..], Some("x86")));
    }

    #[test]
    fn sources_that_disagree_give_the_build_most_patches_accept() {
        let w = wanted(
            vec![
                pinned("A", json!([{"ARM64_V8A": 5}])),
                pinned("B", json!([{"ARM64_V8A": 4}])),
                pinned("C", json!([{"ARM64_V8A": 4}])),
            ],
            &Abi::ALL,
        );
        assert_eq!(w.codes(), [4, 5]);
    }

    #[test]
    fn a_few_pinned_patches_only_prefer_their_build() {
        let free = |n| patch(n, true, Some(&["1.0"]), json!([]), json!({}));
        let w = wanted(
            vec![pinned("A", json!([{"ARM64_V8A": 5}])), free("B"), free("C")],
            &Abi::ALL,
        );
        assert!(!w.strict);
        assert_eq!(w.codes(), [5]);
        assert_eq!(
            wanted(vec![free("B")], &Abi::ALL),
            Wanted {
                abis: Abi::ALL.to_vec(),
                ..Default::default()
            }
        );
    }
}
