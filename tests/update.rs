use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

use dongleless::update::{
    CHECK_INTERVAL, Checker, Hop, LATEST_RELEASE_URL, MAX_REDIRECTS, PUBLIC_KEY, PublicKey,
    Release, ReleaseSource, SETUP_ARGUMENTS, Version, is_allowed_url, next_hop,
    parse_latest_release, setup_name, signature_name, verify_setup, watch,
};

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

#[test]
fn watching_checks_at_once_publishes_a_new_version_once_and_never_downloads() {
    let source = FakeSource::answering(vec![
        Err("offline".to_owned()),
        Ok(Some(release("0.6.0"))),
        Ok(Some(release("0.6.0"))),
        Err("offline".to_owned()),
        Ok(Some(release("0.7.0"))),
    ]);
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));
    let (stop_sender, stop) = channel::<()>();
    let published = Cell::new(Vec::new());

    watch(&checker, &stop, Duration::ZERO, |found| {
        let mut seen = published.take();
        seen.push(found);
        let done = seen.len() == 2;
        published.set(seen);
        if done {
            stop_sender.send(()).unwrap();
        }
    });

    assert_eq!(published.take(), [version("0.6.0"), version("0.7.0")]);
    assert_eq!(source.checks.get(), 5);
    assert!(source.downloads.borrow().is_empty());
}

#[test]
fn watching_ends_when_told_to_stop() {
    let source = FakeSource::default();
    let root = tempfile::tempdir().unwrap();
    let checker = Checker::new(&source, version("0.5.0"), downloads_folder(&root));
    let (stop_sender, stop) = channel::<()>();
    drop(stop_sender);

    watch(&checker, &stop, CHECK_INTERVAL, |_| {
        panic!("nothing to publish")
    });

    assert_eq!(source.checks.get(), 1);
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

    assert_eq!(applied, version("0.6.0"));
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

    checker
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
}
