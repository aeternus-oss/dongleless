//! Updates from this repository's GitHub Releases.
//!
//! The tray asks a [`Checker`] for a newer release on the [`Schedule`]: [`FIRST_CHECK_DELAY`]
//! after it starts, then every [`CHECK_INTERVAL`], sooner after a failure. Nothing is
//! downloaded until the user picks the update in the menu, which calls [`Checker::apply`]: it
//! downloads the setup into the data folder, checks its minisign signature against
//! [`PUBLIC_KEY`] and the release version, and only then runs it with [`SETUP_ARGUMENTS`].
//! The setup closes and restarts Dongleless.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use minisign_verify::PublicKey;
use serde_json::Value;

use crate::win32::http::Response;

/// Where the tray learns about the newest release.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/aeternus-oss/dongleless/releases/latest";
/// How often the tray checks while nothing fails.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// The first check waits until sign-in has settled.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(90);
/// The waits after one, two, three and four failed checks in a row; after more, the tray
/// waits [`CHECK_INTERVAL`] again.
pub const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
    Duration::from_secs(60 * 60),
];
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

/// A release version: three plain numbers, compared in order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Reads `MAJOR.MINOR.PATCH`; anything else, such as a prerelease suffix, is refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let refused = || format!("{text:?} is not a version such as 1.2.3");
        let mut numbers = text.split('.').map(|part| {
            let plain = !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part == "0" || !part.starts_with('0'));
            plain.then(|| part.parse::<u64>().ok()).flatten()
        });
        let mut next = || numbers.next().flatten().ok_or_else(refused);
        let version = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        if numbers.next().is_some() {
            return Err(refused());
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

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

/// Gets `url` through `request`, which makes one request and writes only a success's body,
/// and follows its redirects as [`next_hop`] allows. Nothing outside [`is_allowed_url`] is
/// ever requested.
pub fn fetch(
    url: &str,
    mut request: impl FnMut(&str) -> Result<Response, String>,
) -> Result<(), String> {
    if !is_allowed_url(url) {
        return Err(format!("Refusing to connect to {url}"));
    }
    let mut url = url.to_owned();
    let mut redirects_followed = 0;
    loop {
        let response = request(&url)?;
        match next_hop(
            &url,
            response.status,
            response.location.as_deref(),
            redirects_followed,
        )? {
            Hop::Arrived => return Ok(()),
            Hop::Redirect(next) => {
                url = next;
                redirects_followed += 1;
            }
        }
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
        self.poll().ok().flatten()
    }

    /// The newer release, or `None`; a failing source is logged and returned.
    pub fn poll(&self) -> Result<Option<Version>, String> {
        self.newer()
            .map(|newer| newer.map(|release| release.version))
            .inspect_err(|error| log::warn!("Cannot check for updates: {error}"))
    }

    fn newer(&self) -> Result<Option<Release>, String> {
        let latest = self.source.latest()?;
        Ok(latest.filter(|release| release.version > self.current))
    }

    /// Downloads the newer release's setup, verifies it and hands it to `launch`. A setup
    /// that fails any step is deleted and never launched. The setup cannot be changed from
    /// its verification until the returned [`Installed`] is dropped.
    pub fn apply(
        &self,
        launch: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<Installed, String> {
        let release = self
            .newer()
            .inspect_err(|error| log::warn!("Cannot check for updates: {error}"))
            .ok()
            .flatten()
            .ok_or_else(|| "There is no newer release to install".to_owned())?;
        fs::create_dir_all(&self.folder)
            .map_err(|error| format!("Cannot create {}: {error}", self.folder.display()))?;
        remove_downloads(&self.folder);
        let setup = self.folder.join(setup_name(&release.version));
        let outcome = self.fetch_verify_and_launch(&release, &setup, launch);
        if outcome.is_err() {
            remove_downloads(&self.folder);
        }
        outcome.map(|lock| Installed {
            version: release.version,
            lock,
        })
    }

    fn fetch_verify_and_launch(
        &self,
        release: &Release,
        setup: &Path,
        launch: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<File, String> {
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

        // The handle denies writes, renames and deletion while it lives, so the bytes
        // verified are the bytes run.
        let (lock, bytes) = open_locked(setup)
            .map_err(|error| format!("Cannot read {}: {error}", setup.display()))?;
        verify_setup(&bytes, &signature, &self.public_key, &release.version)?;
        launch(setup)?;
        Ok(lock)
    }
}

/// A verified setup that was started, locked against writes, renames and deletion while this
/// lives.
#[derive(Debug)]
pub struct Installed {
    version: Version,
    lock: File,
}

impl Installed {
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// Keeps the setup locked until this process exits, and returns its version.
    pub fn keep_until_exit(self) -> Version {
        std::mem::forget(self.lock);
        self.version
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

/// When the checks run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub first_check: Duration,
    pub retries: [Duration; 4],
    pub interval: Duration,
}

impl Schedule {
    /// [`FIRST_CHECK_DELAY`], [`RETRY_DELAYS`] and [`CHECK_INTERVAL`].
    pub const STANDARD: Self = Self {
        first_check: FIRST_CHECK_DELAY,
        retries: RETRY_DELAYS,
        interval: CHECK_INTERVAL,
    };

    /// The wait before the next check after `failures` failed checks in a row.
    pub fn delay_after(&self, failures: u32) -> Duration {
        let retry = usize::try_from(failures)
            .ok()
            .and_then(|failures| failures.checked_sub(1))
            .and_then(|index| self.retries.get(index));
        retry.copied().unwrap_or(self.interval)
    }
}

/// Checks on `schedule`, publishing each newer release once, until `wait`, which waits the
/// given time, returns `false`. It never downloads anything.
pub fn watch<S: ReleaseSource>(
    checker: &Checker<S>,
    schedule: &Schedule,
    mut wait: impl FnMut(Duration) -> bool,
    mut publish: impl FnMut(Version),
) {
    let mut published: Option<Version> = None;
    let mut failures: u32 = 0;
    let mut delay = schedule.first_check;
    while wait(delay) {
        match checker.poll() {
            Ok(newest) => {
                failures = 0;
                if let Some(newest) = newest
                    && published.as_ref() != Some(&newest)
                {
                    published = Some(newest.clone());
                    publish(newest);
                }
            }
            Err(_) => failures = failures.saturating_add(1),
        }
        delay = schedule.delay_after(failures);
    }
}

/// The running version, from `Cargo.toml`.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml holds a valid version")
}

#[cfg(windows)]
pub use github::{GithubReleases, install_update};

#[cfg(windows)]
mod github {
    use std::io::Write;
    use std::path::Path;
    use std::time::Duration;

    use crate::win32::http::{self, Limits};

    use super::{
        Checker, Installed, LATEST_RELEASE_URL, Release, ReleaseSource, SETUP_ARGUMENTS,
        current_version, fetch, parse_latest_release,
    };

    const RELEASE_LIMIT_BYTES: u64 = 1024 * 1024;
    const RELEASE_TIME: Duration = Duration::from_secs(60);
    const DOWNLOAD_TIME: Duration = Duration::from_secs(15 * 60);

    /// The releases of this repository, over HTTPS through WinHTTP, so Windows' proxy, TLS
    /// and certificates apply.
    #[derive(Debug, Default)]
    pub struct GithubReleases;

    impl GithubReleases {
        pub fn new() -> Self {
            Self
        }

        fn get(
            &self,
            url: &str,
            sink: &mut dyn Write,
            max_bytes: u64,
            total: Duration,
        ) -> Result<(), String> {
            let limits = Limits {
                max_bytes,
                total,
                ..Limits::default()
            };
            fetch(url, |hop| {
                http::get(hop, sink, &limits).map_err(|error| format!("Cannot get {hop}: {error}"))
            })
        }
    }

    impl ReleaseSource for GithubReleases {
        fn latest(&self) -> Result<Option<Release>, String> {
            let mut body = Vec::new();
            self.get(
                LATEST_RELEASE_URL,
                &mut body,
                RELEASE_LIMIT_BYTES,
                RELEASE_TIME,
            )?;
            parse_latest_release(&body)
        }

        fn download(
            &self,
            url: &str,
            destination: &mut dyn Write,
            limit: u64,
        ) -> Result<(), String> {
            self.get(url, destination, limit, DOWNLOAD_TIME)
        }
    }

    /// Downloads, verifies and starts the newer release's setup from `folder`. The caller
    /// must then quit, so the setup can replace the program.
    pub fn install_update(folder: &Path) -> Result<Installed, String> {
        let checker = Checker::new(GithubReleases::new(), current_version(), folder.to_owned());
        checker.apply(|setup| {
            let arguments: Vec<String> = SETUP_ARGUMENTS.map(str::to_owned).to_vec();
            let directory = setup.parent().unwrap_or(folder);
            crate::win32::launch_detached(setup, &arguments, directory)
                .map_err(|error| format!("Cannot start {}: {error}", setup.display()))
        })
    }
}
