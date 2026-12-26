//! App stores that original APKs are downloaded from: Google Play (the
//! latest version only, needs an account) and APKPure (older versions,
//! unofficial API). Downloads are only trusted after their signing
//! certificate matches the app's pinned one (see `apk_files`).

pub mod apkmirror;
mod apkpure;
mod icon;
mod play;

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use async_trait::async_trait;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, TS)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
#[ts(export)]
pub enum Store {
    Play,
    Apkpure,
}

impl Store {
    pub fn label(self) -> &'static str {
        match self {
            Store::Play => "Google Play",
            Store::Apkpure => "APKPure",
        }
    }
}

/// Whether two version codes are the same build to Morphe, which compares
/// the low 32 bits (the high ones are Android's rarely used major version).
pub fn same_code(a: i64, b: i64) -> bool {
    a as i32 == b as i32
}

/// A build a store offers: one version name can have several, told apart by
/// their version codes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteVersion {
    pub version: String,
    pub version_code: Option<i64>,
}

/// The Google Play account APKs are downloaded with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayAccount {
    pub email: String,
    /// Long-lived token from the one-time OAuth exchange.
    pub aas_token: String,
    /// Device profile Play serves splits for (gpapi codename).
    pub device: String,
}

/// Why Google Play can't be used.
pub const NO_PLAY_ACCOUNT: &str = "no Google Play account is set up (Settings)";

/// Device profile used when none is chosen: an arm64 Pixel.
pub const DEFAULT_PLAY_DEVICE: &str = "px_9a";

/// Device profiles (gpapi codenames) Play can be asked to serve for. The
/// device decides the splits: CPU architecture, screen density, language.
pub const PLAY_DEVICES: &[(&str, &str)] = &[
    ("px_9a", "Pixel 9a (arm64)"),
    ("sm_s25u", "Galaxy S25 Ultra (arm64)"),
    ("px_tablet", "Pixel Tablet (arm64)"),
    ("google_kiwi_x86_64", "Google Play Games on PC (x86_64)"),
];

/// Talks to the stores. Swapped for a fake in tests.
#[async_trait]
pub trait AppStores: Send + Sync {
    /// Exchanges the one-time `oauth_token` cookie for a long-lived AAS
    /// token and checks the account can log in.
    async fn play_sign_in(&self, email: &str, oauth_token: &str, device: &str) -> anyhow::Result<PlayAccount>;

    /// Builds `store` offers for `package`, newest first. Play offers only
    /// the latest; `play` is needed for it.
    async fn versions(
        &self,
        store: Store,
        package: &str,
        play: Option<&PlayAccount>,
    ) -> anyhow::Result<Vec<RemoteVersion>>;

    /// Downloads `version` into `dir` and returns the file: an .apk, or for
    /// split APKs an .apks/.xapk bundle. With a version code only that build
    /// will do; `abi` says which architecture it is for, if known.
    async fn download(
        &self,
        store: Store,
        package: &str,
        version: &RemoteVersion,
        abi: Option<&str>,
        play: Option<&PlayAccount>,
        dir: &Path,
    ) -> anyhow::Result<PathBuf>;

    /// The icon `store` shows for `package`; `None` if it doesn't have the
    /// app. Needs no account.
    async fn icon(&self, store: Store, package: &str) -> anyhow::Result<Option<Vec<u8>>>;

    /// APKMirror's page for a build, for the admin to download it there;
    /// `None` if it isn't known.
    async fn apkmirror_page(
        &self,
        package: &str,
        version: &str,
        abi: &str,
        version_code: Option<i64>,
    ) -> anyhow::Result<Option<String>>;
}

/// The real stores.
pub struct HttpStores {
    http: reqwest::Client,
    /// For looking up icons: the answers are large unless compressed.
    pages: reqwest::Client,
    /// Morphe's link service.
    links: reqwest::Client,
    play: play::PlayClients,
}

impl HttpStores {
    pub fn new() -> anyhow::Result<Self> {
        let client = || reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(20));
        Ok(Self {
            http: client().no_gzip().build()?,
            pages: client().build()?,
            links: apkmirror::client()?,
            play: Default::default(),
        })
    }
}

#[async_trait]
impl AppStores for HttpStores {
    async fn play_sign_in(&self, email: &str, oauth_token: &str, device: &str) -> anyhow::Result<PlayAccount> {
        play::sign_in(email, oauth_token, device).await
    }

    async fn versions(
        &self,
        store: Store,
        package: &str,
        play: Option<&PlayAccount>,
    ) -> anyhow::Result<Vec<RemoteVersion>> {
        match store {
            Store::Play => {
                let account = play.context("no Google Play account is set up (Settings)")?;
                self.play
                    .latest(account, package)
                    .await
                    .map(|v| v.into_iter().collect())
            }
            Store::Apkpure => apkpure::versions(&self.http, package).await,
        }
    }

    async fn download(
        &self,
        store: Store,
        package: &str,
        version: &RemoteVersion,
        abi: Option<&str>,
        play: Option<&PlayAccount>,
        dir: &Path,
    ) -> anyhow::Result<PathBuf> {
        match store {
            Store::Play => {
                let account = play.context("no Google Play account is set up (Settings)")?;
                self.play.download(&self.http, account, package, version, dir).await
            }
            Store::Apkpure => apkpure::download(&self.http, package, version, abi, dir).await,
        }
    }

    async fn icon(&self, store: Store, package: &str) -> anyhow::Result<Option<Vec<u8>>> {
        match store {
            Store::Play => icon::play(&self.pages, package).await,
            Store::Apkpure => icon::apkpure(&self.pages, package).await,
        }
    }

    async fn apkmirror_page(
        &self,
        package: &str,
        version: &str,
        abi: &str,
        version_code: Option<i64>,
    ) -> anyhow::Result<Option<String>> {
        apkmirror::page(&self.links, package, version, abi, version_code).await
    }
}

/// Longest a single file download may take.
const DOWNLOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Streams `url` into `dest`.
async fn fetch_to(http: &reqwest::Client, url: &str, dest: &Path) -> anyhow::Result<()> {
    let res = http
        .get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .context("downloading")?;
    if !res.status().is_success() {
        bail!("download failed with {}", res.status());
    }
    let mut file = tokio::fs::File::create(dest).await?;
    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        file.write_all(&chunk.context("downloading")?).await?;
    }
    file.flush().await?;
    Ok(())
}

/// Newest first, by version, then version code.
fn sort_newest_first(versions: &mut [RemoteVersion]) {
    versions.sort_by(|a, b| {
        crate::metadata::compare_versions(&b.version, &a.version).then(b.version_code.cmp(&a.version_code))
    });
}
