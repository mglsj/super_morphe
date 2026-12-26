//! Finds the APKMirror page of an exact build. APKMirror has no public API;
//! Morphe's own link service knows the page addresses, and the Morphe app
//! uses it for the same purpose.

use reqwest::{Url, header::LOCATION, redirect};

const SERVICE_HOST: &str = "api.morphe.software";
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
const MAX_HOPS: usize = 4;

/// Follows the service's own redirects and stops at the one that leaves it:
/// only its address is wanted, not the page.
pub(super) fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(redirect::Policy::custom(|a| {
            if a.url().scheme() == "https" && a.url().host_str() == Some(SERVICE_HOST) && a.previous().len() < MAX_HOPS
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
}

/// `None` when the service doesn't know the build.
pub(super) async fn page(
    http: &reqwest::Client,
    package: &str,
    version: &str,
    abi: &str,
    version_code: Option<i64>,
) -> anyhow::Result<Option<String>> {
    let res = http.get(lookup(package, version, abi, version_code)).send().await?;
    if !res.status().is_redirection() {
        res.error_for_status()?;
        return Ok(None);
    }
    let target = res.headers().get(LOCATION).and_then(|l| l.to_str().ok());
    Ok(target.and_then(apkmirror_page))
}

/// The service takes the code only when there is one: with an empty last
/// part it finds nothing.
fn lookup(package: &str, version: &str, abi: &str, version_code: Option<i64>) -> Url {
    let mut query = format!("{package}~{version}~{abi}");
    if let Some(code) = version_code {
        query += &format!("~{code}");
    }
    let mut url = Url::parse("https://api.morphe.software/v2/web-search/").expect("a valid address");
    url.path_segments_mut().expect("has a path").pop_if_empty().push(&query);
    url
}

/// The service sends builds it doesn't know to a web search, and its answer
/// is where the reader's browser goes: accept APKMirror's app pages only.
fn apkmirror_page(target: &str) -> Option<String> {
    let url = Url::parse(target).ok()?;
    let known = url.scheme() == "https"
        && matches!(url.host_str(), Some("www.apkmirror.com" | "apkmirror.com"))
        && url.path().starts_with("/apk/");
    known.then(|| url.into())
}

/// APKMirror's search for the version, for builds the service doesn't know.
pub fn search_url(package: &str, version: &str) -> String {
    let search = format!("{package} {version}");
    let params = [
        ("post_type", "app_release"),
        ("searchtype", "apk"),
        ("s", search.trim()),
    ];
    Url::parse_with_params("https://www.apkmirror.com/", params)
        .expect("a valid address")
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_leaves_out_an_unknown_code() {
        assert_eq!(
            lookup("com.example.app", "1.2", "arm64-v8a", Some(34)).as_str(),
            "https://api.morphe.software/v2/web-search/com.example.app~1.2~arm64-v8a~34"
        );
        assert!(
            lookup("com.example.app", "1.2", "arm64-v8a", None)
                .as_str()
                .ends_with("~arm64-v8a")
        );
        // A version can't lead elsewhere on the service.
        assert_eq!(
            lookup("a.b", "../x?y", "x86", None).path(),
            "/v2/web-search/a.b~..%2Fx%3Fy~x86"
        );
    }

    #[test]
    fn accepts_only_apkmirror_app_pages() {
        let page = "https://www.apkmirror.com/apk/example/app/app-1-2-release/app-1-2-android-apk-download/";
        assert_eq!(apkmirror_page(page).as_deref(), Some(page));
        for other in [
            "https://google.com/search?q=apkmirror.com",
            "http://www.apkmirror.com/apk/example/",
            "https://www.apkmirror.com.example.org/apk/x/",
            "https://www.apkmirror.com/wp-login.php",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(apkmirror_page(other), None, "{other}");
        }
    }

    #[test]
    fn search_names_the_package_and_version() {
        assert_eq!(
            search_url("com.example.app", "1.2"),
            "https://www.apkmirror.com/?post_type=app_release&searchtype=apk&s=com.example.app+1.2"
        );
    }

    /// Needs the internet: `cargo test live_apkmirror -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_apkmirror() {
        let http = client().unwrap();
        for (package, version, abi, code) in [
            ("com.google.android.youtube", "21.35.448", "arm64-v8a", None),
            ("com.facebook.katana", "591.1.0.61.56", "armeabi-v7a", Some(708120119)),
        ] {
            let found = page(&http, package, version, abi, code).await.unwrap();
            println!("{package} {version}: {found:?}");
            assert!(found.is_some());
        }
        let unknown = page(&http, "org.example.unknownapp", "1.2.3", "arm64-v8a", Some(5))
            .await
            .unwrap();
        assert_eq!(unknown, None);
    }
}
