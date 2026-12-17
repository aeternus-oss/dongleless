//! Updates from this repository's GitHub Releases.
//!
//! The tray asks a [`Checker`] for a newer release at startup and every [`CHECK_INTERVAL`].
//! Nothing is downloaded until the user picks the update in the menu, which calls
//! [`Checker::apply`]: it downloads the setup into the data folder, checks its minisign
//! signature against [`PUBLIC_KEY`] and the release version, and only then runs it with
//! [`SETUP_ARGUMENTS`]. The setup closes and restarts Dongleless.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub use minisign_verify::PublicKey;
pub use semver::Version;
use serde_json::Value;

/// Where the tray learns about the newest release.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/aeternus-oss/dongleless/releases/latest";
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// The minisign key that signs every release setup.
pub const PUBLIC_KEY: &str = "untrusted comment: minisign2 public key F0BFE36B8233C5B4
U0y0xTOCa+O/8DU+sr4RJsteUe6O2BymzSygsJkGm+6Ajeh7omIOujWQ";
/// Inno Setup runs without questions but with its progress window, and never reboots.
pub const SETUP_ARGUMENTS: [&str; 4] = ["/SILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART"];
/// The most a setup download may weigh; the program itself stays under 6 MiB.
pub const SETUP_LIMIT_BYTES: u64 = 64 * 1024 * 1024;
/// SLH-DSA signatures are about 10 KiB once encoded.
pub const SIGNATURE_LIMIT_BYTES: u64 = 64 * 1024;
const SETUP_PREFIX: &str = "Dongleless-Setup-";
const ALLOWED_HOSTS: [&str; 2] = ["api.github.com", "github.com"];
const ALLOWED_HOST_SUFFIX: &str = ".githubusercontent.com";

/// The setup file of a release.
pub fn setup_name(version: &Version) -> String {
    format!("{SETUP_PREFIX}{version}.exe")
}

/// The minisign signature file of a release's setup.
pub fn signature_name(version: &Version) -> String {
    format!("{}.minisig", setup_name(version))
}

/// A release offered by GitHub, with the addresses of its setup and signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub setup_url: String,
    pub signature_url: String,
}

/// Reads the answer of [`LATEST_RELEASE_URL`]: `None` for a draft or prerelease, an error
/// when the tag is not a version or the setup or its signature is missing.
pub fn parse_latest_release(json: &[u8]) -> Result<Option<Release>, String> {
    let release: Value = serde_json::from_slice(json)
        .map_err(|error| format!("The release is not valid JSON: {error}"))?;
    let flag = |name: &str| release.get(name).and_then(Value::as_bool) == Some(true);
    if flag("draft") || flag("prerelease") {
        return Ok(None);
    }
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("The release has no tag")?;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|error| format!("The release tag {tag} is not a version: {error}"))?;
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let url_of = |name: String| -> Result<String, String> {
        let url = assets
            .iter()
            .find(|asset| asset.get("name").and_then(Value::as_str) == Some(name.as_str()))
            .and_then(|asset| asset.get("browser_download_url"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("The release {version} has no {name}"))?;
        if !is_allowed_url(url) {
            return Err(format!("The release {version} serves {name} from {url}"));
        }
        Ok(url.to_owned())
    };
    Ok(Some(Release {
        setup_url: url_of(setup_name(&version))?,
        signature_url: url_of(signature_name(&version))?,
        version,
    }))
}

/// `true` for an HTTPS address on GitHub's API, site or download hosts, with no user name
/// or port.
pub fn is_allowed_url(url: &str) -> bool {
    let Some(scheme) = url.get(..8) else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https://") {
        return false;
    }
    let rest = &url[8..];
    let Some(end) = rest.find('/') else {
        return false;
    };
    let host = rest[..end].to_ascii_lowercase();
    if host.contains(['@', ':', '?', '#', '\\']) {
        return false;
    }
    ALLOWED_HOSTS.contains(&host.as_str())
        || host
            .strip_suffix(ALLOWED_HOST_SUFFIX)
            .is_some_and(|name| !name.is_empty() && !name.ends_with('.'))
}

/// The most redirects followed for one request.
pub const MAX_REDIRECTS: usize = 5;

/// Where a request goes after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hop {
    /// The answer is the file asked for.
    Arrived,
    /// Ask this allowed address next.
    Redirect(String),
}

/// Decides what follows an answer with `status` and `location` to `url`, after
/// `redirects_followed` redirects. A redirect must name an absolute address that
/// [`is_allowed_url`] accepts, and at most [`MAX_REDIRECTS`] are followed.
pub fn next_hop(
    url: &str,
    status: u16,
    location: Option<&str>,
    redirects_followed: usize,
) -> Result<Hop, String> {
    match status {
        200..=299 => Ok(Hop::Arrived),
        300..=399 => {
            if redirects_followed >= MAX_REDIRECTS {
                return Err(format!("{url} redirects too often"));
            }
            let next = location.ok_or_else(|| format!("{url} redirects nowhere"))?;
            if !is_allowed_url(next) {
                return Err(format!("{url} redirects to {next}, which is refused"));
            }
            Ok(Hop::Redirect(next.to_owned()))
        }
        _ => Err(format!("{url} answered {status}")),
    }
}

/// Checks that `signature` is a minisign signature of `setup` by `public_key` whose trusted
/// comment is exactly `version:<version>`, so an older setup cannot pass for a newer one.
pub fn verify_setup(
    setup: &[u8],
    signature: &[u8],
    public_key: &PublicKey,
    version: &Version,
) -> Result<(), String> {
    let text =
        std::str::from_utf8(signature).map_err(|_| "The signature is not text".to_owned())?;
    let signature = minisign_verify::Signature::decode(text)
        .map_err(|error| format!("The signature cannot be read: {error}"))?;
    public_key
        .verify(setup, &signature, false)
        .map_err(|error| format!("The setup signature is wrong: {error}"))?;
    let expected = format!("version:{version}");
    if signature.trusted_comment().trim() != expected {
        return Err(format!(
            "The setup is signed for '{}', not '{expected}'",
            signature.trusted_comment()
        ));
    }
    Ok(())
}

/// Where releases come from.
pub trait ReleaseSource {
    /// The newest published release, or `None` when there is none.
    fn latest(&self) -> Result<Option<Release>, String>;
    /// Writes the file at `url` to `destination`, failing once it passes `limit` bytes.
    fn download(&self, url: &str, destination: &mut dyn Write, limit: u64) -> Result<(), String>;
}

/// Tells whether a newer release than the running one exists, and installs it on request.
pub struct Checker<S> {
    source: S,
    current: Version,
    folder: PathBuf,
    public_key: PublicKey,
}

impl<S: ReleaseSource> Checker<S> {
    /// Downloads go to `folder`, and setups must be signed with [`PUBLIC_KEY`].
    pub fn new(source: S, current: Version, folder: PathBuf) -> Self {
        let public_key = PublicKey::decode(PUBLIC_KEY).expect("PUBLIC_KEY is a minisign key");
        Self {
            source,
            current,
            folder,
            public_key,
        }
    }

    /// Accepts setups signed with `public_key` instead of [`PUBLIC_KEY`].
    pub fn with_public_key(self, public_key: PublicKey) -> Self {
        Self { public_key, ..self }
    }

    /// The newer release, or `None`; a failing source is logged and counts as none.
    pub fn check(&self) -> Option<Version> {
        self.newer().map(|release| release.version)
    }

    fn newer(&self) -> Option<Release> {
        match self.source.latest() {
            Ok(latest) => latest.filter(|release| release.version > self.current),
            Err(error) => {
                log::warn!("Cannot check for updates: {error}");
                None
            }
        }
    }

    /// Downloads the newer release's setup, verifies it and hands it to `launch`, and returns
    /// its version. A setup that fails any step is deleted and never launched. The setup
    /// cannot be changed between its verification and `launch`.
    pub fn apply(
        &self,
        launch: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<Version, String> {
        let release = self
            .newer()
            .ok_or_else(|| "There is no newer release to install".to_owned())?;
        fs::create_dir_all(&self.folder)
            .map_err(|error| format!("Cannot create {}: {error}", self.folder.display()))?;
        remove_downloads(&self.folder);
        let setup = self.folder.join(setup_name(&release.version));
        let outcome = self.fetch_verify_and_launch(&release, &setup, launch);
        if outcome.is_err() {
            remove_downloads(&self.folder);
        }
        outcome.map(|()| release.version)
    }

    fn fetch_verify_and_launch(
        &self,
        release: &Release,
        setup: &Path,
        launch: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut signature = Vec::new();
        self.source
            .download(
                &release.signature_url,
                &mut signature,
                SIGNATURE_LIMIT_BYTES,
            )
            .map_err(|error| format!("Cannot download the signature: {error}"))?;
        let partial = partial_path(setup);
        let mut file = File::create(&partial)
            .map_err(|error| format!("Cannot create {}: {error}", partial.display()))?;
        self.source
            .download(&release.setup_url, &mut file, SETUP_LIMIT_BYTES)
            .map_err(|error| format!("Cannot download the setup: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Cannot save the setup: {error}"))?;
        drop(file);
        fs::rename(&partial, setup).map_err(|error| format!("Cannot save the setup: {error}"))?;

        // The handle denies writes, renames and deletion until the setup has started, so the
        // bytes verified are the bytes run.
        let (_lock, bytes) = open_locked(setup)
            .map_err(|error| format!("Cannot read {}: {error}", setup.display()))?;
        verify_setup(&bytes, &signature, &self.public_key, &release.version)?;
        launch(setup)
    }
}

fn partial_path(setup: &Path) -> PathBuf {
    let mut name = setup.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// Opens `path` so that, on Windows, nobody can write, rename or delete it while the handle
/// lives, and reads it whole.
fn open_locked(path: &Path) -> io::Result<(File, Vec<u8>)> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        options.share_mode(FILE_SHARE_READ);
    }
    let mut file = options.open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((file, bytes))
}

/// Deletes the setups downloaded earlier from `folder`; one still running stays.
pub fn remove_downloads(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(SETUP_PREFIX) {
            continue;
        }
        if let Err(error) = fs::remove_file(entry.path()) {
            log::info!("Cannot delete {}: {error}", entry.path().display());
        }
    }
}

/// Checks at once and then every `interval` until `stop` is heard or dropped, publishing
/// each newer release once. It never downloads anything.
pub fn watch<S: ReleaseSource>(
    checker: &Checker<S>,
    stop: &Receiver<()>,
    interval: Duration,
    mut publish: impl FnMut(Version),
) {
    let mut published: Option<Version> = None;
    loop {
        if let Some(newest) = checker.check() {
            if published.as_ref() != Some(&newest) {
                published = Some(newest.clone());
                publish(newest);
            }
        }
        if stop.recv_timeout(interval) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// The running version, from `Cargo.toml`.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml holds a valid version")
}

#[cfg(windows)]
pub use github::{install_update, GithubReleases};

#[cfg(windows)]
mod github {
    use std::io::Write;
    use std::path::Path;
    use std::time::Duration;

    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    use super::{
        current_version, is_allowed_url, next_hop, parse_latest_release, Checker, Hop, Release,
        ReleaseSource, LATEST_RELEASE_URL, SETUP_ARGUMENTS,
    };

    const RELEASE_LIMIT_BYTES: u64 = 1024 * 1024;
    const TIMEOUT: Duration = Duration::from_secs(10 * 60);

    /// The releases of this repository, over HTTPS with Windows' own TLS and certificates.
    pub struct GithubReleases {
        agent: ureq::Agent,
    }

    impl Default for GithubReleases {
        fn default() -> Self {
            Self::new()
        }
    }

    impl GithubReleases {
        pub fn new() -> Self {
            let tls = TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build();
            let config = ureq::Agent::config_builder()
                .tls_config(tls)
                .https_only(true)
                // Redirects are followed by hand, so every host is checked.
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(TIMEOUT))
                .user_agent(concat!("Dongleless/", env!("CARGO_PKG_VERSION")))
                .build();
            Self {
                agent: ureq::Agent::new_with_config(config),
            }
        }

        fn get(&self, url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
            if !is_allowed_url(url) {
                return Err(format!("Refusing to connect to {url}"));
            }
            let mut url = url.to_owned();
            let mut redirects_followed = 0;
            loop {
                let response = self
                    .agent
                    .get(&url)
                    .header(
                        "Accept",
                        "application/vnd.github+json, application/octet-stream",
                    )
                    .call()
                    .map_err(|error| format!("Cannot reach {url}: {error}"))?;
                let location = response
                    .headers()
                    .get("location")
                    .and_then(|location| location.to_str().ok());
                match next_hop(
                    &url,
                    response.status().as_u16(),
                    location,
                    redirects_followed,
                )? {
                    Hop::Arrived => return Ok(response),
                    Hop::Redirect(next) => {
                        url = next;
                        redirects_followed += 1;
                    }
                }
            }
        }
    }

    impl ReleaseSource for GithubReleases {
        fn latest(&self) -> Result<Option<Release>, String> {
            let body = self
                .get(LATEST_RELEASE_URL)?
                .into_body()
                .into_with_config()
                .limit(RELEASE_LIMIT_BYTES)
                .read_to_vec()
                .map_err(|error| format!("Cannot read the latest release: {error}"))?;
            parse_latest_release(&body)
        }

        fn download(
            &self,
            url: &str,
            destination: &mut dyn Write,
            limit: u64,
        ) -> Result<(), String> {
            let mut body = self
                .get(url)?
                .into_body()
                .into_with_config()
                .limit(limit)
                .reader();
            std::io::copy(&mut body, destination)
                .map(drop)
                .map_err(|error| format!("Cannot download {url}: {error}"))
        }
    }

    /// Downloads, verifies and starts the newer release's setup from `folder`. The caller
    /// must then quit, so the setup can replace the program.
    pub fn install_update(folder: &Path) -> Result<super::Version, String> {
        let checker = Checker::new(GithubReleases::new(), current_version(), folder.to_owned());
        checker.apply(|setup| {
            let arguments: Vec<String> = SETUP_ARGUMENTS.map(str::to_owned).to_vec();
            let directory = setup.parent().unwrap_or(folder);
            crate::win32::launch_detached(setup, &arguments, directory)
                .map_err(|error| format!("Cannot start {}: {error}", setup.display()))
        })
    }
}
