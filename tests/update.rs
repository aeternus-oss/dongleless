use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dongleless::update::{
    CHECK_INTERVAL, Checker, FIRST_CHECK_DELAY, Hop, LATEST_RELEASE_URL, MAX_REDIRECTS, PUBLIC_KEY,
    PublicKey, RETRY_DELAYS, Release, ReleaseSource, SETUP_ARGUMENTS, Schedule, Version, fetch,
    is_allowed_url, next_hop, parse_latest_release, setup_name, signature_name, verify_setup,
    watch,
};
use dongleless::win32::http::{HttpError, Limits, Response, copy_body, split_https_url};

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// A key pair made for the tests, so nothing secret is ever stored.
struct Signer {
    public_key: minisign::PublicKey,
    secret_key: minisign::SecretKey,
}

impl Signer {
    fn new() -> Self {
        Self::with(minisign::KeyAlgorithm::Ed25519)
    }

    fn with(algorithm: minisign::KeyAlgorithm) -> Self {
        let pair = minisign::KeyPair::generate_unencrypted_keypair(algorithm).unwrap();
        Self {
            public_key: pair.pk,
            secret_key: pair.sk,
        }
    }

    fn verifier(&self) -> PublicKey {
        PublicKey::decode(&self.public_key.to_box().unwrap().to_string()).unwrap()
    }

    fn sign(&self, data: &[u8], trusted_comment: &str) -> Vec<u8> {
        minisign::sign(
            Some(&self.public_key),
            &self.secret_key,
            data,
            Some(trusted_comment),
            None,
        )
        .unwrap()
        .to_string()
        .into_bytes()
    }
}

const SETUP: &[u8] = b"MZ pretend setup";

fn release(text: &str) -> Release {
    let version = version(text);
    Release {
        setup_url: format!(
            "https://github.com/aeternus-oss/dongleless/releases/download/v{version}/{}",
            setup_name(&version)
        ),
        signature_url: format!(
            "https://github.com/aeternus-oss/dongleless/releases/download/v{version}/{}",
            signature_name(&version)
        ),
        version,
    }
}

/// A release source that answers from a script and serves files from memory.
#[derive(Default)]
struct FakeSource {
    answers: RefCell<Vec<Result<Option<Release>, String>>>,
    checks: Cell<usize>,
    files: Vec<(String, Result<Vec<u8>, String>)>,
    downloads: RefCell<Vec<String>>,
}

impl FakeSource {
    fn answering(answers: Vec<Result<Option<Release>, String>>) -> Self {
        Self {
            answers: RefCell::new(answers),
            ..Self::default()
        }
    }

    fn offering(release: Release, setup: &[u8], signature: Option<Vec<u8>>) -> Self {
        let mut files = vec![(release.setup_url.clone(), Ok(setup.to_vec()))];
        if let Some(signature) = signature {
            files.push((release.signature_url.clone(), Ok(signature)));
        }
        Self {
            files,
            ..Self::answering(vec![Ok(Some(release))])
        }
    }
}

impl ReleaseSource for &FakeSource {
    fn latest(&self) -> Result<Option<Release>, String> {
        self.checks.set(self.checks.get() + 1);
        let mut answers = self.answers.borrow_mut();
        if answers.len() > 1 {
            answers.remove(0)
        } else {
            answers.first().cloned().unwrap_or(Ok(None))
        }
    }

    fn download(&self, url: &str, destination: &mut dyn Write, limit: u64) -> Result<(), String> {
        self.downloads.borrow_mut().push(url.to_owned());
        let (_, file) = self
            .files
            .iter()
            .find(|(served, _)| served == url)
            .ok_or_else(|| format!("404 for {url}"))?;
        let bytes = file.clone()?;
        if bytes.len() as u64 > limit {
            return Err("too large".to_owned());
        }
        destination
            .write_all(&bytes)
            .map_err(|error| error.to_string())
    }
}

/// A folder with a space and non-ASCII letters, like a real user profile can have.
fn downloads_folder(root: &tempfile::TempDir) -> PathBuf {
    root.path().join("Usuário Ñandú").join("Dongleless")
}

fn files_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_newer_release_is_reported_without_downloading_it() {
    let source = FakeSource::answering(vec![Ok(Some(release("0.6.0")))]);
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

    assert_eq!(checker.check(), Some(version("0.6.0")));
    assert!(source.downloads.borrow().is_empty());
}

#[test]
fn the_same_or_an_older_release_is_not_an_update() {
    for newest in ["0.5.0", "0.4.0"] {
        let source = FakeSource::answering(vec![Ok(Some(release(newest)))]);
        let root = tempfile::tempdir().unwrap();
        let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

        assert_eq!(checker.check(), None, "{newest}");
    }
}

#[test]
fn no_release_and_a_failing_source_are_no_update() {
    for answer in [Ok(None), Err("network is down".to_owned())] {
        let source = FakeSource::answering(vec![answer]);
        let root = tempfile::tempdir().unwrap();
        let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

        assert_eq!(checker.check(), None);
        assert!(source.downloads.borrow().is_empty());
    }
}

/// Runs [`watch`] with `schedule` until `checks` checks have run, and returns the delays it
/// waited and the versions it published.
fn watched(
    checker: &Checker<&FakeSource>,
    schedule: &Schedule,
    checks: usize,
) -> (Vec<Duration>, Vec<Version>) {
    let waits = RefCell::new(Vec::new());
    let published = RefCell::new(Vec::new());
    watch(
        checker,
        schedule,
        |delay| {
            waits.borrow_mut().push(delay);
            waits.borrow().len() <= checks
        },
        |found| published.borrow_mut().push(found),
    );
    (waits.into_inner(), published.into_inner())
}

const MINUTE: Duration = Duration::from_secs(60);

#[test]
fn watching_waits_first_publishes_a_new_version_once_and_never_downloads() {
    let source = FakeSource::answering(vec![
        Err("offline".to_owned()),
        Ok(Some(release("0.6.0"))),
        Ok(Some(release("0.6.0"))),
        Err("offline".to_owned()),
        Ok(Some(release("0.7.0"))),
    ]);
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

    let (waits, published) = watched(&checker, &Schedule::STANDARD, 5);

    assert_eq!(waits[0], FIRST_CHECK_DELAY);
    assert_eq!(published, [version("0.6.0"), version("0.7.0")]);
    assert_eq!(source.checks.get(), 5);
    assert!(source.downloads.borrow().is_empty());
}

#[test]
fn a_failed_check_is_retried_after_1_5_15_and_60_minutes_then_every_6_hours() {
    let source = FakeSource::answering(vec![Err("no network".to_owned())]);
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

    let (waits, _) = watched(&checker, &Schedule::STANDARD, 6);

    assert_eq!(
        waits,
        [
            Duration::from_secs(90),
            MINUTE,
            5 * MINUTE,
            15 * MINUTE,
            60 * MINUTE,
            CHECK_INTERVAL,
            CHECK_INTERVAL,
        ]
    );
}

#[test]
fn a_successful_check_resets_the_retries() {
    let source = FakeSource::answering(vec![
        Err("offline".to_owned()),
        Err("offline".to_owned()),
        Ok(None),
        Err("offline".to_owned()),
        Ok(None),
    ]);
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

    let (waits, _) = watched(&checker, &Schedule::STANDARD, 5);

    assert_eq!(
        waits,
        [
            FIRST_CHECK_DELAY,
            MINUTE,
            5 * MINUTE,
            CHECK_INTERVAL,
            MINUTE,
            CHECK_INTERVAL,
        ]
    );
}

#[test]
fn the_schedule_starts_after_90_seconds_and_retries_before_returning_to_6_hours() {
    assert_eq!(FIRST_CHECK_DELAY, Duration::from_secs(90));
    assert_eq!(RETRY_DELAYS, [MINUTE, 5 * MINUTE, 15 * MINUTE, 60 * MINUTE]);
    let schedule = Schedule::STANDARD;
    assert_eq!(schedule.delay_after(0), CHECK_INTERVAL);
    assert_eq!(schedule.delay_after(1), MINUTE);
    assert_eq!(schedule.delay_after(4), 60 * MINUTE);
    assert_eq!(schedule.delay_after(5), CHECK_INTERVAL);
    assert_eq!(schedule.delay_after(u32::MAX), CHECK_INTERVAL);
}

#[test]
fn watching_ends_when_told_to_stop_even_before_the_first_check() {
    let source = FakeSource::default();
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));

    let (waits, _) = watched(&checker, &Schedule::STANDARD, 0);

    assert_eq!(waits, [FIRST_CHECK_DELAY]);
    assert_eq!(source.checks.get(), 0);
}

#[test]
fn the_check_runs_every_6_hours_against_this_repositorys_latest_release() {
    assert_eq!(CHECK_INTERVAL, Duration::from_secs(6 * 60 * 60));
    assert_eq!(
        LATEST_RELEASE_URL,
        "https://api.github.com/repos/aeternus-oss/dongleless/releases/latest"
    );
}

#[test]
fn the_release_public_key_parses() {
    assert!(PUBLIC_KEY.contains("F0BFE36B8233C5B4"));
    PublicKey::decode(PUBLIC_KEY).expect("the embedded minisign public key parses");
}

#[test]
fn asset_names_carry_the_version() {
    assert_eq!(setup_name(&version("0.6.0")), "Dongleless-Setup-0.6.0.exe");
    assert_eq!(
        signature_name(&version("0.6.0")),
        "Dongleless-Setup-0.6.0.exe.minisig"
    );
}

#[test]
fn the_setup_runs_silently_with_a_progress_window_and_no_restart() {
    assert_eq!(
        SETUP_ARGUMENTS,
        ["/SILENT", "/SP-", "/SUPPRESSMSGBOXES", "/NORESTART"]
    );
}

fn release_json(tag: &str, assets: &[(&str, &str)]) -> Vec<u8> {
    let assets: Vec<serde_json::Value> = assets
        .iter()
        .map(|(name, url)| serde_json::json!({"name": name, "browser_download_url": url}))
        .collect();
    serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false, "assets": assets})
        .to_string()
        .into_bytes()
}

const DOWNLOAD: &str = "https://github.com/aeternus-oss/dongleless/releases/download/v0.6.0/";

#[test]
fn the_latest_release_names_its_setup_and_signature() {
    let json = release_json(
        "v0.6.0",
        &[
            ("SHA256SUMS", &format!("{DOWNLOAD}SHA256SUMS")),
            (
                "Dongleless-Setup-0.6.0.exe.minisig",
                &format!("{DOWNLOAD}Dongleless-Setup-0.6.0.exe.minisig"),
            ),
            (
                "Dongleless-Setup-0.6.0.exe",
                &format!("{DOWNLOAD}Dongleless-Setup-0.6.0.exe"),
            ),
        ],
    );

    assert_eq!(parse_latest_release(&json).unwrap(), Some(release("0.6.0")));
}

#[test]
fn a_release_without_a_setup_or_signature_is_refused() {
    for missing in [
        "Dongleless-Setup-0.6.0.exe",
        "Dongleless-Setup-0.6.0.exe.minisig",
    ] {
        let assets: Vec<(&str, String)> = [
            "Dongleless-Setup-0.6.0.exe",
            "Dongleless-Setup-0.6.0.exe.minisig",
        ]
        .into_iter()
        .filter(|name| *name != missing)
        .map(|name| (name, format!("{DOWNLOAD}{name}")))
        .collect();
        let assets: Vec<(&str, &str)> = assets
            .iter()
            .map(|(name, url)| (*name, url.as_str()))
            .collect();

        assert!(
            parse_latest_release(&release_json("v0.6.0", &assets)).is_err(),
            "{missing}"
        );
    }
}

#[test]
fn a_release_with_assets_of_another_version_or_host_is_refused() {
    let other_version = release_json(
        "v0.6.0",
        &[
            (
                "Dongleless-Setup-0.5.0.exe",
                &format!("{DOWNLOAD}Dongleless-Setup-0.5.0.exe"),
            ),
            (
                "Dongleless-Setup-0.5.0.exe.minisig",
                &format!("{DOWNLOAD}Dongleless-Setup-0.5.0.exe.minisig"),
            ),
        ],
    );
    assert!(parse_latest_release(&other_version).is_err());

    let elsewhere = release_json(
        "v0.6.0",
        &[
            (
                "Dongleless-Setup-0.6.0.exe",
                "https://example.com/Dongleless-Setup-0.6.0.exe",
            ),
            (
                "Dongleless-Setup-0.6.0.exe.minisig",
                &format!("{DOWNLOAD}Dongleless-Setup-0.6.0.exe.minisig"),
            ),
        ],
    );
    assert!(parse_latest_release(&elsewhere).is_err());
}

#[test]
fn a_tag_that_is_not_a_version_is_an_error() {
    assert!(parse_latest_release(&release_json("nightly", &[])).is_err());
    assert!(parse_latest_release(b"not json").is_err());
}

#[test]
fn only_https_to_github_hosts_is_allowed() {
    for allowed in [
        "https://api.github.com/repos/aeternus-oss/dongleless/releases/latest",
        "https://github.com/aeternus-oss/dongleless/releases/download/v0.6.0/x.exe",
        "https://objects.githubusercontent.com/github-production-release-asset/1?a=b",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1",
        "HTTPS://GitHub.com/x",
    ] {
        assert!(is_allowed_url(allowed), "{allowed}");
    }
    for refused in [
        "http://github.com/x",
        "https://github.com.evil.example/x",
        "https://evil.example/github.com",
        "https://githubusercontent.com/x",
        "https://evilgithubusercontent.com/x",
        "https://github.com@evil.example/x",
        "https://user@github.com/x",
        "https://github.com:8443/x",
        "https://github.com",
        "ftp://github.com/x",
        "/relative/path",
    ] {
        assert!(!is_allowed_url(refused), "{refused}");
    }
}

#[test]
fn a_setup_signed_for_its_version_verifies() {
    let signer = Signer::new();
    let signature = signer.sign(SETUP, "version:0.6.0");

    verify_setup(SETUP, &signature, &signer.verifier(), &version("0.6.0")).unwrap();
}

#[test]
fn a_post_quantum_signature_like_the_release_keys_verifies_and_binds_the_version() {
    let signer = Signer::with(minisign::KeyAlgorithm::SlhDsa);
    let signature = signer.sign(SETUP, "version:0.6.0");

    verify_setup(SETUP, &signature, &signer.verifier(), &version("0.6.0")).unwrap();
    assert!(verify_setup(SETUP, &signature, &signer.verifier(), &version("0.6.1")).is_err());
    assert!(
        verify_setup(
            b"MZ other",
            &signature,
            &signer.verifier(),
            &version("0.6.0")
        )
        .is_err()
    );
}

#[test]
fn a_wrong_signature_or_one_for_another_version_does_not_verify() {
    let signer = Signer::new();
    let stranger = Signer::new();
    let six = version("0.6.0");
    let cases = [
        ("another file", signer.sign(b"MZ other", "version:0.6.0")),
        ("another key", stranger.sign(SETUP, "version:0.6.0")),
        ("another version", signer.sign(SETUP, "version:0.5.9")),
        ("a longer version", signer.sign(SETUP, "version:0.6.0.1")),
        ("no version", signer.sign(SETUP, "timestamp:1 file:x")),
        (
            "not a signature",
            b"untrusted comment: x\nnot base64\n".to_vec(),
        ),
        ("empty", Vec::new()),
    ];
    for (case, signature) in cases {
        assert!(
            verify_setup(SETUP, &signature, &signer.verifier(), &six).is_err(),
            "{case}"
        );
    }
}

/// Records what the checker asks to run, and whether the setup was still there and intact.
struct Launches {
    runs: RefCell<Vec<(PathBuf, Vec<u8>)>>,
}

impl Launches {
    fn new() -> Self {
        Self {
            runs: RefCell::new(Vec::new()),
        }
    }

    fn launch(&self, setup: &Path) -> Result<(), String> {
        let bytes = std::fs::read(setup).map_err(|error| error.to_string())?;
        self.runs.borrow_mut().push((setup.to_path_buf(), bytes));
        Ok(())
    }
}

#[test]
fn applying_downloads_verifies_and_runs_the_setup_from_the_downloads_folder() {
    let signer = Signer::new();
    let source = FakeSource::offering(
        release("0.6.0"),
        SETUP,
        Some(signer.sign(SETUP, "version:0.6.0")),
    );
    let root = tempfile::tempdir().unwrap();
    let folder = downloads_folder(&root);
    let checker =
        Checker::new(&source, version("0.5.0"), folder.clone()).with_public_key(signer.verifier());
    let launches = Launches::new();

    let applied = checker.apply(|setup| launches.launch(setup)).unwrap();

    assert_eq!(applied.version(), &version("0.6.0"));
    let runs = launches.runs.borrow();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].0, folder.join("Dongleless-Setup-0.6.0.exe"));
    assert_eq!(runs[0].1, SETUP);
    assert_eq!(files_in(&folder), ["Dongleless-Setup-0.6.0.exe"]);
}

#[test]
fn a_setup_with_a_missing_wrong_or_other_version_signature_is_deleted_and_never_run() {
    let signer = Signer::new();
    let stranger = Signer::new();
    let cases = [
        ("missing", None),
        ("another key", Some(stranger.sign(SETUP, "version:0.6.0"))),
        (
            "another file",
            Some(signer.sign(b"MZ older", "version:0.6.0")),
        ),
        (
            "an older setup under a newer tag",
            Some(signer.sign(SETUP, "version:0.5.1")),
        ),
    ];
    for (case, signature) in cases {
        let source = FakeSource::offering(release("0.6.0"), SETUP, signature);
        let root = tempfile::tempdir().unwrap();
        let folder = downloads_folder(&root);
        let checker = Checker::new(&source, version("0.5.0"), folder.clone())
            .with_public_key(signer.verifier());
        let launches = Launches::new();

        assert!(
            checker.apply(|setup| launches.launch(setup)).is_err(),
            "{case}"
        );
        assert!(launches.runs.borrow().is_empty(), "{case}");
        assert!(
            files_in(&folder).is_empty(),
            "{case}: {:?}",
            files_in(&folder)
        );
    }
}

#[test]
fn a_failed_download_leaves_no_partial_setup() {
    let signer = Signer::new();
    let offered = release("0.6.0");
    let source = FakeSource {
        files: vec![(
            offered.setup_url.clone(),
            Err("connection reset".to_owned()),
        )],
        ..FakeSource::answering(vec![Ok(Some(offered))])
    };
    let root = tempfile::tempdir().unwrap();
    let folder = downloads_folder(&root);
    let checker =
        Checker::new(&source, version("0.5.0"), folder.clone()).with_public_key(signer.verifier());
    let launches = Launches::new();

    assert!(checker.apply(|setup| launches.launch(setup)).is_err());
    assert!(launches.runs.borrow().is_empty());
    assert!(files_in(&folder).is_empty(), "{:?}", files_in(&folder));
}

#[test]
fn applying_never_downgrades_or_reinstalls() {
    let signer = Signer::new();
    for offered in ["0.5.0", "0.4.0"] {
        let source = FakeSource::offering(
            release(offered),
            SETUP,
            Some(signer.sign(SETUP, &format!("version:{offered}"))),
        );
        let root = tempfile::tempdir().unwrap();
        let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root))
            .with_public_key(signer.verifier());
        let launches = Launches::new();

        assert!(checker.apply(|setup| launches.launch(setup)).is_err());
        assert!(launches.runs.borrow().is_empty());
        assert!(source.downloads.borrow().is_empty());
    }
}

#[test]
fn a_setup_that_cannot_start_is_deleted() {
    let signer = Signer::new();
    let source = FakeSource::offering(
        release("0.6.0"),
        SETUP,
        Some(signer.sign(SETUP, "version:0.6.0")),
    );
    let root = tempfile::tempdir().unwrap();
    let folder = downloads_folder(&root);
    let checker =
        Checker::new(&source, version("0.5.0"), folder.clone()).with_public_key(signer.verifier());

    assert!(checker.apply(|_| Err("blocked".to_owned())).is_err());
    assert!(files_in(&folder).is_empty());
}

#[test]
fn applying_replaces_earlier_downloads() {
    let signer = Signer::new();
    let source = FakeSource::offering(
        release("0.6.0"),
        SETUP,
        Some(signer.sign(SETUP, "version:0.6.0")),
    );
    let root = tempfile::tempdir().unwrap();
    let folder = downloads_folder(&root);
    std::fs::create_dir_all(&folder).unwrap();
    for stale in [
        "Dongleless-Setup-0.5.5.exe",
        "Dongleless-Setup-0.6.0.exe",
        "Dongleless-Setup-0.6.0.exe.part",
    ] {
        std::fs::write(folder.join(stale), b"stale").unwrap();
    }
    std::fs::write(folder.join("dongleless.log"), b"kept").unwrap();
    let checker =
        Checker::new(&source, version("0.5.0"), folder.clone()).with_public_key(signer.verifier());
    let launches = Launches::new();

    checker.apply(|setup| launches.launch(setup)).unwrap();

    assert_eq!(launches.runs.borrow()[0].1, SETUP);
    assert_eq!(
        files_in(&folder),
        ["Dongleless-Setup-0.6.0.exe", "dongleless.log"]
    );
}

#[test]
fn main_runs_no_installer_framework_first() {
    let main =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    assert!(!main.to_lowercase().contains("velopack"));
}

const ASSET: &str = "https://github.com/aeternus-oss/dongleless/releases/download/v0.6.0/x.exe";
const STORAGE: &str = "https://release-assets.githubusercontent.com/asset/1?sig=a";

#[test]
fn a_success_arrives_and_a_redirect_to_github_storage_is_followed() {
    assert_eq!(next_hop(ASSET, 200, None, 0), Ok(Hop::Arrived));
    assert_eq!(
        next_hop(ASSET, 302, Some(STORAGE), 0),
        Ok(Hop::Redirect(STORAGE.to_owned()))
    );
}

#[test]
fn a_redirect_off_github_is_refused() {
    for location in [
        "https://evil.example/x",
        "http://github.com/x",
        "https://github.com.evil.example/x",
    ] {
        assert!(
            next_hop(ASSET, 302, Some(location), 0).is_err(),
            "{location}"
        );
    }
}

#[test]
fn a_relative_or_missing_location_is_refused() {
    for location in [Some("/aeternus-oss/dongleless/x.exe"), Some("x.exe"), None] {
        assert!(next_hop(ASSET, 302, location, 0).is_err(), "{location:?}");
    }
}

#[test]
fn a_sixth_redirect_is_refused() {
    assert_eq!(MAX_REDIRECTS, 5);
    assert_eq!(
        next_hop(ASSET, 302, Some(STORAGE), MAX_REDIRECTS - 1),
        Ok(Hop::Redirect(STORAGE.to_owned()))
    );
    assert!(next_hop(ASSET, 302, Some(STORAGE), MAX_REDIRECTS).is_err());
}

#[test]
fn an_error_status_is_refused() {
    for status in [404, 403, 500, 100] {
        assert!(next_hop(ASSET, status, None, 0).is_err(), "{status}");
    }
}

/// The setup stays locked from its verification until it starts, and a real program starts
/// while the lock is held.
#[cfg(windows)]
#[test]
fn the_verified_setup_cannot_be_changed_and_still_starts() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_Dongleless")).unwrap();
    let signer = Signer::new();
    let source = FakeSource::offering(
        release("0.6.0"),
        &program,
        Some(signer.sign(&program, "version:0.6.0")),
    );
    let root = tempfile::tempdir().unwrap();
    let folder = downloads_folder(&root);
    let checker =
        Checker::new(&source, version("0.5.0"), folder.clone()).with_public_key(signer.verifier());

    let setup = folder.join("Dongleless-Setup-0.6.0.exe");
    let installed = checker
        .apply(|setup| {
            assert!(
                std::fs::OpenOptions::new().write(true).open(setup).is_err(),
                "the setup opened for writing"
            );
            assert!(
                std::fs::rename(setup, setup.with_extension("swapped")).is_err(),
                "the setup was renamed"
            );
            assert!(
                std::fs::remove_file(setup).is_err(),
                "the setup was deleted"
            );
            dongleless::win32::launch_detached(setup, &["--version".to_owned()], &folder)
                .map_err(|error| format!("the setup did not start: {error}"))
        })
        .unwrap();

    assert!(
        std::fs::OpenOptions::new()
            .write(true)
            .open(&setup)
            .is_err(),
        "the setup opened for writing after it started"
    );
    drop(installed);
    // Windows also refuses to write a program while it runs, so wait for it to exit.
    let writable = (0..100).any(|_| {
        let opened = std::fs::OpenOptions::new().write(true).open(&setup).is_ok();
        if !opened {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        opened
    });
    assert!(
        writable,
        "the setup stayed locked after the handle was dropped"
    );
}

#[test]
fn versions_are_three_plain_numbers_compared_numerically() {
    assert_eq!(version("0.6.0").to_string(), "0.6.0");
    assert!(version("0.10.0") > version("0.9.9"));
    assert!(version("1.0.0") > version("0.99.99"));
    assert!(version("0.6.1") > version("0.6.0"));
    assert_eq!(version("0.6.0"), version("0.6.0"));
    for refused in [
        "",
        "nightly",
        "1",
        "1.2",
        "1.2.3.4",
        "1.2.x",
        "01.2.3",
        "1.02.3",
        "1.2.-3",
        "+1.2.3",
        "1.2.3-rc.1",
        "1.2.3+build",
        " 1.2.3",
        "1..3",
        "99999999999999999999.0.0",
    ] {
        assert!(Version::parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn the_running_version_is_the_one_in_cargo_toml() {
    assert_eq!(
        dongleless::update::current_version().to_string(),
        env!("CARGO_PKG_VERSION")
    );
}

type Answer<'a> = (&'a str, u16, Option<&'a str>, &'a [u8]);

/// Serves each address from a script, writing the body of a success into the sink.
fn scripted(
    answers: &[Answer<'_>],
    sink: &mut Vec<u8>,
    asked: &mut Vec<String>,
) -> Result<(), String> {
    fetch(ASSET, |url| {
        asked.push(url.to_owned());
        let (_, status, location, body) = answers
            .iter()
            .find(|(served, ..)| *served == url)
            .ok_or_else(|| format!("nothing at {url}"))?;
        if (200..300).contains(status) {
            sink.extend_from_slice(body);
        }
        Ok(Response {
            status: *status,
            location: location.map(str::to_owned),
        })
    })
}

#[test]
fn fetching_follows_a_redirect_to_github_storage() {
    let (mut sink, mut asked) = (Vec::new(), Vec::new());

    scripted(
        &[
            (ASSET, 302, Some(STORAGE), b""),
            (STORAGE, 200, None, b"MZ"),
        ],
        &mut sink,
        &mut asked,
    )
    .unwrap();

    assert_eq!(sink, b"MZ");
    assert_eq!(asked, [ASSET, STORAGE]);
}

#[test]
fn fetching_refuses_a_redirect_outside_github_without_asking_it() {
    let (mut sink, mut asked) = (Vec::new(), Vec::new());

    let refused = scripted(
        &[
            (ASSET, 302, Some("https://evil.example/x.exe"), b""),
            ("https://evil.example/x.exe", 200, None, b"evil"),
        ],
        &mut sink,
        &mut asked,
    );

    assert!(refused.is_err());
    assert_eq!(asked, [ASSET]);
    assert!(sink.is_empty());
}

#[test]
fn fetching_stops_after_too_many_redirects_or_an_error_status() {
    let loop_to_itself = [(ASSET, 302, Some(ASSET), &b""[..])];
    let (mut sink, mut asked) = (Vec::new(), Vec::new());
    assert!(scripted(&loop_to_itself, &mut sink, &mut asked).is_err());
    assert_eq!(asked.len(), MAX_REDIRECTS + 1);

    let missing = [(ASSET, 404, None, &b"not found"[..])];
    let (mut sink, mut asked) = (Vec::new(), Vec::new());
    assert!(scripted(&missing, &mut sink, &mut asked).is_err());
    assert!(sink.is_empty());
}

#[test]
fn fetching_never_asks_an_address_outside_github() {
    let mut asked = 0;
    let refused = fetch("https://evil.example/x", |_| {
        asked += 1;
        Ok(Response {
            status: 200,
            location: None,
        })
    });

    assert!(refused.is_err());
    assert_eq!(asked, 0);
}

#[test]
fn an_https_address_splits_into_host_and_path() {
    assert_eq!(
        split_https_url("https://api.github.com/repos/x/releases/latest"),
        Some(("api.github.com", "/repos/x/releases/latest"))
    );
    assert_eq!(
        split_https_url("HTTPS://objects.githubusercontent.com/a/1?sig=b&x=%20"),
        Some(("objects.githubusercontent.com", "/a/1?sig=b&x=%20"))
    );
    for refused in [
        "http://github.com/x",
        "https://github.com",
        "https:///x",
        "https://user@github.com/x",
        "https://github.com:8443/x",
        "https://github.com/x#fragment",
        "https://github.com/x y",
        "ftp://github.com/x",
    ] {
        assert_eq!(split_https_url(refused), None, "{refused}");
    }
}

/// Hands out `body` in reads of at most `chunk` bytes.
fn reader(body: &[u8], chunk: usize) -> impl FnMut(&mut [u8]) -> Result<usize, HttpError> + '_ {
    let mut offset = 0;
    move |buffer: &mut [u8]| {
        let size = chunk.min(buffer.len()).min(body.len() - offset);
        buffer[..size].copy_from_slice(&body[offset..offset + size]);
        offset += size;
        Ok(size)
    }
}

fn limits(max_bytes: u64) -> Limits {
    Limits {
        max_bytes,
        ..Limits::default()
    }
}

#[test]
fn a_body_is_streamed_to_the_sink_up_to_its_limit() {
    let body = vec![7u8; 100_000];
    let mut sink = Vec::new();

    let copied = copy_body(reader(&body, 3000), &mut sink, &limits(100_000)).unwrap();

    assert_eq!(copied, 100_000);
    assert_eq!(sink, body);
}

#[test]
fn a_body_over_its_limit_is_refused() {
    let body = vec![7u8; 1001];
    let mut sink = Vec::new();

    let refused = copy_body(reader(&body, 300), &mut sink, &limits(1000));

    assert!(
        matches!(refused, Err(HttpError::TooLarge(1000))),
        "{refused:?}"
    );
    assert!(sink.len() <= 1000);
}

#[test]
fn a_body_that_takes_too_long_is_refused() {
    let body = vec![7u8; 10];
    let mut sink = Vec::new();
    let slow = Limits {
        total: Duration::ZERO,
        ..Limits::default()
    };

    let refused = copy_body(reader(&body, 1), &mut sink, &slow);

    assert!(matches!(refused, Err(HttpError::TimedOut)), "{refused:?}");
}

#[test]
fn each_phase_of_a_request_has_its_own_timeout() {
    let limits = Limits::default();
    for phase in [limits.resolve, limits.connect, limits.send, limits.receive] {
        assert!(
            phase > Duration::ZERO && phase <= Duration::from_secs(60),
            "{phase:?}"
        );
    }
    assert!(limits.total >= limits.receive);
}

/// Every other test fakes the transport: this one runs the real WinHTTP request against
/// GitHub, because a broken updater could never deliver its own fix.
#[cfg(windows)]
#[test]
fn winhttp_reaches_github_and_leaves_redirects_to_the_updater() {
    use dongleless::update::{GithubReleases, ReleaseSource, fetch, is_allowed_url};
    use dongleless::win32::http;

    // Shared CI addresses can run out of anonymous API requests; a 403 or 429 still proves
    // that the request was sent and its status read.
    match GithubReleases::new().latest() {
        Ok(release) => assert!(release.is_some()),
        Err(error) => assert!(
            error.ends_with("answered 403") || error.ends_with("answered 429"),
            "{error}"
        ),
    }

    let asset = "https://github.com/aeternus-oss/dongleless/releases/download/v0.5.0/SHA256SUMS";
    let mut statuses = Vec::new();
    let mut body = Vec::new();
    fetch(asset, |url| {
        let response = http::get(url, &mut body, &Limits::default()).map_err(|e| e.to_string())?;
        if let Some(location) = &response.location {
            assert!(is_allowed_url(location), "{location}");
        }
        statuses.push(response.status);
        Ok(response)
    })
    .unwrap();

    assert_eq!(statuses.first(), Some(&302), "{statuses:?}");
    assert!(!body.is_empty());
}
