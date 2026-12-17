//! Updates from this repository's GitHub Releases, through Velopack.
//!
//! The tray asks a [`Checker`] for a newer release at startup and every [`CHECK_INTERVAL`].
//! Nothing is downloaded until the user picks the update in the menu, which calls
//! [`apply_and_restart`]. The Velopack install and uninstall hooks add and remove the
//! sign-in entry.

use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub use semver::Version;

use crate::connect::ConnectProcesses;

/// The repository whose releases carry `releases.win.json`.
pub const REPOSITORY: &str = "https://github.com/aeternus-oss/dongleless";
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// The key under `HKEY_CURRENT_USER` that starts programs at sign-in.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "Dongleless";

/// Where releases come from.
pub trait ReleaseSource {
    /// The newest release this program can update to, or `None` when there is none.
    fn newest(&self) -> Result<Option<Version>, String>;
    /// Downloads the newest release and has it installed once this program exits.
    fn apply(&self) -> Result<(), String>;
}

/// Tells whether a newer release than the running one exists.
pub struct Checker<S> {
    source: S,
    current: Version,
}

impl<S: ReleaseSource> Checker<S> {
    pub fn new(source: S, current: Version) -> Self {
        Self { source, current }
    }

    /// The newer release, or `None`; a failing source is logged and counts as none.
    pub fn check(&self) -> Option<Version> {
        match self.source.newest() {
            Ok(newest) => newest.filter(|newest| *newest > self.current),
            Err(error) => {
                log::warn!("Cannot check for updates: {error}");
                None
            }
        }
    }

    /// Downloads the update and has it installed once this program exits.
    pub fn apply(&self) -> Result<(), String> {
        self.source.apply()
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

/// The quoted path of the Velopack stub that starts the installed program: the file of the
/// same name one folder above `current\`, so the sign-in entry survives updates.
pub fn run_command(installed_program: &Path) -> Option<String> {
    let name = installed_program.file_name()?;
    let install_folder = installed_program.parent()?.parent()?;
    if install_folder.as_os_str().is_empty() {
        return None;
    }
    Some(format!("\"{}\"", install_folder.join(name).display()))
}

/// Closes Connect when it still runs with a debugging port, as Quit would, and returns
/// whether it did. Velopack ends this program before uninstalling it, so the tray never gets
/// to close Connect itself. Closing waits at most [`crate::connect::CLOSE_TIMEOUT`].
pub fn close_unlocked_connect(processes: &mut impl ConnectProcesses) -> io::Result<bool> {
    let unlocked = processes
        .running()?
        .iter()
        .any(|process| process.debugging_port.is_some());
    if unlocked {
        processes.close()?;
    }
    Ok(unlocked)
}

/// The releases of [`REPOSITORY`], read by Velopack from `releases.win.json`.
pub struct GithubReleases {
    manager: velopack::UpdateManager,
}

impl GithubReleases {
    /// Fails when this program was not installed by Velopack, such as in a development build.
    pub fn new() -> Result<Self, String> {
        let source = velopack::sources::GithubSource::new(REPOSITORY, None, false);
        let manager = velopack::UpdateManager::new(source, None, None)
            .map_err(|error| format!("Updates are off: {error}"))?;
        Ok(Self { manager })
    }

    fn available(&self) -> Result<Option<velopack::UpdateInfo>, String> {
        match self.manager.check_for_updates() {
            Ok(velopack::UpdateCheck::UpdateAvailable(update)) => Ok(Some(*update)),
            Ok(_) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl ReleaseSource for GithubReleases {
    fn newest(&self) -> Result<Option<Version>, String> {
        let Some(update) = self.available()? else {
            return Ok(None);
        };
        Version::parse(&update.TargetFullRelease.Version)
            .map(Some)
            .map_err(|error| format!("The release version is not valid: {error}"))
    }

    fn apply(&self) -> Result<(), String> {
        let update = self
            .available()?
            .ok_or_else(|| "There is no update to apply".to_owned())?;
        self.manager
            .download_updates(&update, None)
            .map_err(|error| format!("Cannot download the update: {error}"))?;
        self.manager
            .wait_exit_then_apply_updates(&update, true, true, Vec::<String>::new())
            .map_err(|error| format!("Cannot start the update: {error}"))
    }
}

/// The running version, from `Cargo.toml`.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml holds a valid version")
}

/// Downloads the newest release and starts the Velopack updater, which waits for this program
/// to exit, installs the release and starts it again. The caller must then quit.
pub fn apply_and_restart() -> Result<(), String> {
    Checker::new(GithubReleases::new()?, current_version()).apply()
}

/// Adds the install and uninstall hooks, which run without any window and well within
/// Velopack's 30 seconds.
#[cfg(windows)]
pub fn with_install_hooks(app: velopack::VelopackApp<'_>) -> velopack::VelopackApp<'_> {
    app.on_after_install_fast_callback(|_| hooks::installed())
        .on_before_uninstall_fast_callback(|_| hooks::uninstalling())
}

/// The hooks only exist on Windows.
#[cfg(not(windows))]
pub fn with_install_hooks(app: velopack::VelopackApp<'_>) -> velopack::VelopackApp<'_> {
    app
}

#[cfg(windows)]
mod hooks {
    use super::{close_unlocked_connect, run_command, RUN_KEY, RUN_VALUE};
    use crate::connect::WindowsConnectProcesses;
    use crate::win32::{registry, shell};

    pub fn installed() {
        crate::app::start_logging();
        let program = match std::env::current_exe() {
            Ok(program) => program,
            Err(error) => {
                log::error!("Cannot find the installed program: {error}");
                return;
            }
        };
        let Some(command) = run_command(&program) else {
            log::error!("{} is not in an install folder", program.display());
            return;
        };
        match registry::set_user_string(RUN_KEY, RUN_VALUE, &command) {
            Ok(()) => log::info!("Dongleless starts at sign-in with {command}"),
            Err(error) => log::error!("Cannot add the sign-in entry: {error}"),
        }
    }

    pub fn uninstalling() {
        crate::app::start_logging();
        if let Err(error) = registry::delete_user_value(RUN_KEY, RUN_VALUE) {
            log::error!("Cannot remove the sign-in entry: {error}");
        }
        shell::close_tray();
        let mut processes =
            WindowsConnectProcesses::from_environment(crate::win32::system_processes());
        match close_unlocked_connect(&mut processes) {
            Ok(true) => log::info!("Closed Lovense Connect before uninstalling"),
            Ok(false) => {}
            Err(error) => log::error!("Cannot close Lovense Connect: {error}"),
        }
    }
}
