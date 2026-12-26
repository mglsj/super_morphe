//! App icons: Google Play's from its public pages, which need no account, and
//! APKPure's from its app API.

use anyhow::{Context, bail};
use futures_util::StreamExt;
use reqwest::StatusCode;

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const MAX_PAGE: usize = 8 * 1024 * 1024;
const MAX_ICON: usize = 1024 * 1024;

pub(super) async fn play(http: &reqwest::Client, package: &str) -> anyhow::Result<Option<Vec<u8>>> {
    let page = format!("https://play.google.com/store/apps/details?id={package}&hl=en");
    let Some(html) = get(http, &page, MAX_PAGE).await.context("Google Play's page")? else {
        return Ok(None);
    };
    let url = icon_url(&String::from_utf8_lossy(&html)).context("Google Play's page names no icon")?;
    picture(http, &url).await.map(Some)
}

pub(super) async fn apkpure(http: &reqwest::Client, package: &str) -> anyhow::Result<Option<Vec<u8>>> {
    match super::apkpure::icon_url(http, package).await? {
        Some(url) => picture(http, &url).await.map(Some),
        None => Ok(None),
    }
}

/// A picture a store links to, so one that isn't there is an error.
async fn picture(http: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    get(http, url, MAX_ICON)
        .await
        .context("the icon")?
        .context("the store's link to the icon is broken")
}

/// The page's icon, as a 192 pixel square.
fn icon_url(html: &str) -> Option<String> {
    let (_, rest) = html.split_once(r#"<meta property="og:image" content=""#)?;
    let (url, _) = rest.split_once('"')?;
    // What follows `=` is the size and shape.
    let picture = url.split('=').next()?;
    picture
        .starts_with("https://play-lh.googleusercontent.com/")
        .then(|| format!("{picture}=s192"))
}

/// `None` if there is no such page.
async fn get(http: &reqwest::Client, url: &str, max: usize) -> anyhow::Result<Option<Vec<u8>>> {
    let res = http.get(url).timeout(TIMEOUT).send().await?;
    if res.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !res.status().is_success() {
        bail!("failed with {}", res.status());
    }
    let mut bytes = Vec::new();
    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() > max {
            bail!("is larger than expected");
        }
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_icon_and_nothing_from_other_hosts() {
        let page = |url: &str| format!(r#"<head><meta property="og:image" content="{url}"><title>"#);
        assert_eq!(
            icon_url(&page("https://play-lh.googleusercontent.com/aB_c-1=s0-br30")).as_deref(),
            Some("https://play-lh.googleusercontent.com/aB_c-1=s192")
        );
        assert_eq!(icon_url(&page("http://127.0.0.1/x")), None);
        assert_eq!(icon_url("<html>"), None);
    }

    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_play_icon() {
        let http = reqwest::Client::new();
        let icon = play(&http, "com.google.android.youtube").await.unwrap().unwrap();
        assert!(icon.starts_with(b"\x89PNG"), "{:?}", &icon[..8]);
        assert!(play(&http, "does.not.exist.xyz").await.unwrap().is_none());
    }

    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_apkpure_icon() {
        let http = reqwest::Client::new();
        let icon = apkpure(&http, "org.fdroid.fdroid").await.unwrap().unwrap();
        println!("{} bytes, {:02x?}", icon.len(), &icon[..12]);
        assert!(crate::icons::content_type(&icon).is_some());
        assert!(apkpure(&http, "does.not.exist.xyz").await.unwrap().is_none());
    }
}
