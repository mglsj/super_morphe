//! APKPure's app API, as used by EFF's apkeep. Unofficial: it answers a
//! protobuf-like blob without a published schema, so only the fields needed
//! are picked out of it. Each version record is followed by its download link.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use anyhow::{Context, bail};
use regex::bytes::Regex;

use super::{RemoteVersion, fetch_to, same_code, sort_newest_first};
use crate::storage::safe_name;

const VERSIONS_URL: &str = "https://api.pureapk.com/m/v3/cms/app_version?hl=en-US&package_name=";

/// `APKJ` or `XAPKJ`, two raw bytes (hence byte mode), then the download URL.
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s-u)(X?APKJ)..(https?://(?:www\.)?[-a-zA-Z0-9@:%._\+~#=]{1,256}\.[a-zA-Z0-9()]{1,6}\b[-a-zA-Z0-9()@:%_\+.~#?&/=]*)")
        .unwrap()
});

/// The app's icon, repeated in each version's record.
static ICON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)https://image\.winudf\.com/[-a-zA-Z0-9_/]{1,300}/icon\.(?:png|jpg|webp)").unwrap()
});

/// One downloadable file of a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Link {
    pub version: String,
    pub version_code: i64,
    /// Marked as an alternative (`-SECONDARY`) build of its version.
    pub secondary: bool,
    pub bundle: bool,
    pub url: String,
}

async fn fetch(http: &reqwest::Client, package: &str, abi: Option<&str>) -> anyhow::Result<Vec<u8>> {
    let res = http
        .get(format!("{VERSIONS_URL}{package}"))
        .header("x-cv", "3172501")
        .header("x-sv", if abi.is_some() { "35" } else { "29" })
        .header("x-abis", abi.unwrap_or("arm64-v8a,armeabi-v7a,armeabi,x86,x86_64"))
        .header("x-gp", "1")
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .context("asking APKPure for versions")?;
    if !res.status().is_success() {
        bail!("APKPure answered {}", res.status());
    }
    Ok(res.bytes().await?.to_vec())
}

/// A record's start: its version code, version name and where they end.
///
/// The fields are length-prefixed: `*` len digits (version code), `2` len
/// text (version name), then `:(` and 40 hex digits (a SHA-1). Reading them
/// by length keeps names whole that hold spaces or brackets.
fn record_at(body: &[u8], at: usize) -> Option<(i64, String, usize)> {
    let field = |at: usize, tag: u8| -> Option<(&[u8], usize)> {
        if *body.get(at)? != tag {
            return None;
        }
        let len = usize::from(*body.get(at + 1)?);
        // A length over 127 takes two bytes; no version is that long.
        if len == 0 || len > 127 {
            return None;
        }
        Some((body.get(at + 2..at + 2 + len)?, at + 2 + len))
    };
    let (code, next) = field(at, b'*')?;
    if !code.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let code = std::str::from_utf8(code).ok()?.parse().ok()?;
    let (version, next) = field(next, b'2')?;
    let version = std::str::from_utf8(version).ok()?;
    let (sha1, next) = field(next, b':')?;
    let hash = sha1.len() == 40 && sha1.iter().all(u8::is_ascii_hexdigit);
    (hash && !version.trim().is_empty()).then(|| (code, version.to_owned(), next))
}

/// Every file listed, in the store's order. One version name often has
/// several builds, told apart by version code (per CPU, screen density...).
fn parse(body: &[u8]) -> Vec<Link> {
    let mut records = Vec::new();
    let mut at = 0;
    while at < body.len() {
        match record_at(body, at) {
            Some((code, version, end)) => {
                records.push((at, code, version, end));
                at = end;
            }
            None => at += 1,
        }
    }
    let mut out = Vec::new();
    for (i, (_, version_code, version, end)) in records.iter().enumerate() {
        // Stop at the next record: one without a link must not borrow another's.
        let limit = records.get(i + 1).map_or(body.len(), |r| r.0);
        let Some(link) = LINK.captures(&body[*end..limit]) else {
            continue;
        };
        let name = version.strip_suffix("-SECONDARY");
        out.push(Link {
            version: name.unwrap_or(version).to_owned(),
            version_code: *version_code,
            secondary: name.is_some(),
            bundle: &link[1] == b"XAPKJ",
            url: String::from_utf8_lossy(&link[2]).into_owned(),
        });
    }
    out
}

/// Every build offered, newest first.
pub(super) async fn versions(http: &reqwest::Client, package: &str) -> anyhow::Result<Vec<RemoteVersion>> {
    let mut seen = HashSet::new();
    let mut versions: Vec<RemoteVersion> = Vec::new();
    for l in parse(&fetch(http, package, None).await?) {
        if seen.insert((l.version.clone(), l.version_code)) {
            versions.push(RemoteVersion {
                version: l.version,
                version_code: Some(l.version_code),
            });
        }
    }
    sort_newest_first(&mut versions);
    Ok(versions)
}

/// The link to the app's icon, 192 pixels wide.
pub(super) async fn icon_url(http: &reqwest::Client, package: &str) -> anyhow::Result<Option<String>> {
    Ok(find_icon(&fetch(http, package, None).await?))
}

fn find_icon(body: &[u8]) -> Option<String> {
    let url = ICON.find(body)?;
    // APKPure answers 404 without `fakeurl`.
    Some(format!("{}?w=192&fakeurl=1", String::from_utf8_lossy(url.as_bytes())))
}

/// Downloads the build with `version.version_code`, or when that is `None`
/// the store's own pick for the version.
pub(super) async fn download(
    http: &reqwest::Client,
    package: &str,
    version: &RemoteVersion,
    abi: Option<&str>,
    dir: &Path,
) -> anyhow::Result<PathBuf> {
    let find = |links: Vec<Link>| {
        let mut links: Vec<Link> = links.into_iter().filter(|l| l.version == version.version).collect();
        match version.version_code {
            Some(code) => links.retain(|l| same_code(l.version_code, code)),
            // Stable, so the store's order holds within each group.
            None => links.sort_by_key(|l| l.secondary),
        }
        links.into_iter().next()
    };
    // Links expire, so look the version up again. Some builds are listed
    // only when asking as a device of their architecture.
    let mut link = find(parse(&fetch(http, package, None).await?));
    if link.is_none() && abi.is_some() {
        link = find(parse(&fetch(http, package, abi).await?));
    }
    let link = link.with_context(|| match version.version_code {
        Some(c) => format!("APKPure doesn't have {} with version code {c}", version.version),
        None => format!("APKPure no longer offers version {}", version.version),
    })?;
    // The version name is the store's text: never use it as a path unchecked.
    let dest = dir.join(format!(
        "{package}-{}-{}.{}",
        safe_name(&version.version),
        link.version_code,
        if link.bundle { "xapk" } else { "apk" }
    ));
    fetch_to(http, &link.url, &dest)
        .await
        .context("downloading from APKPure")?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(version: &str, code: &str, kind: &str, file: &str) -> Vec<u8> {
        let mut b = b"\x22\x05a.b.c*".to_vec();
        b.push(code.len() as u8);
        b.extend_from_slice(code.as_bytes());
        b.push(b'2');
        b.push(version.len() as u8);
        b.extend_from_slice(version.as_bytes());
        b.extend_from_slice(b":(24bb24c05e47e0aefa68a58a766179d9b613a600A\xff\x01junk");
        if !file.is_empty() {
            b.extend_from_slice(kind.as_bytes());
            b.extend_from_slice(b"\x12\x80https://download.pureapk.com/b/APK/");
            b.extend_from_slice(file.as_bytes());
            b.extend_from_slice(b"?_fn=x&as=1\x00\x01");
        }
        b
    }

    /// Talks to the real API: `cargo test -- --ignored live_apkpure --nocapture`.
    /// `LIVE_PACKAGES` (comma separated) looks at other apps.
    #[tokio::test]
    #[ignore]
    async fn live_apkpure() {
        let http = reqwest::Client::new();
        let packages = std::env::var("LIVE_PACKAGES").unwrap_or_else(|_| "com.google.android.youtube".into());
        for package in packages.split(',') {
            let v = versions(&http, package).await.unwrap();
            let names: HashSet<&str> = v.iter().map(|v| v.version.as_str()).collect();
            println!("{package}: {} builds of {} versions", v.len(), names.len());
            for v in v.iter().take(6) {
                println!("  {:?} {:?}", v.version, v.version_code);
            }
            assert!(v.iter().all(|v| v.version_code.is_some()));
            assert!(!v.is_empty());
        }
    }

    #[test]
    fn finds_the_icon_among_other_pictures() {
        let body = b"\x01https://image.winudf.com/v2/image1/Yg/banner.jpg?w=150&fakeurl=1\x12\x80\
            https://image.winudf.com/v2/user/admin/YWR-t_W/icon.png?w=100&fakeurl=1\xff\x02";
        assert_eq!(
            find_icon(body).as_deref(),
            Some("https://image.winudf.com/v2/user/admin/YWR-t_W/icon.png?w=192&fakeurl=1")
        );
        assert_eq!(find_icon(b"https://example.com/v2/icon.png"), None);
    }

    #[test]
    fn parses_every_build_of_a_version() {
        let mut body = record("460.0.0.45.74", "386614099", "XAPKJ", "a");
        body.extend(record("460.0.0.45.74", "386614098", "XAPKJ", "b"));
        body.extend(record("460.0.0.45.74-SECONDARY", "386614084", "APKJ", "c"));
        let links = parse(&body);
        let got: Vec<_> = links
            .iter()
            .map(|l| (l.version.as_str(), l.version_code, l.secondary, l.bundle))
            .collect();
        assert_eq!(
            got,
            [
                ("460.0.0.45.74", 386614099, false, true),
                ("460.0.0.45.74", 386614098, false, true),
                ("460.0.0.45.74", 386614084, true, false),
            ]
        );
        assert!(links[0].url.ends_with("/a?_fn=x&as=1"), "{}", links[0].url);
    }

    #[test]
    fn keeps_unusual_version_names_whole() {
        for name in ["360.12 - Beta", "8.1 (build_7)", "2026.12.03-release"] {
            assert_eq!(parse(&record(name, "360112", "APKJ", "a"))[0].version, name);
        }
    }

    #[test]
    fn a_record_without_a_link_borrows_none() {
        let mut body = record("2.0", "20", "APKJ", "");
        body.extend(record("1.0", "10", "APKJ", "a"));
        let links = parse(&body);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].version, "1.0");
    }
}
