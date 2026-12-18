# Changelog

All notable changes to Dongleless are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.7.0] - 2026-12-18

You can now choose the language of Dongleless, whatever language Windows uses.

### Added

- The setup always shows the list of languages, with the Windows one already picked, and remembers your choice when you update.
- A **Language** menu on the icon changes the language at once. **Same as Windows** goes back to following Windows.
- The log says whether the language came from your choice or from Windows.

## [0.6.0] - 2026-12-18

This version is easier to install, clearer about what it is doing and lighter on your PC.

### Added

- Dongleless has its own icon: a pink square with Bluetooth-like waves.
- A badge with its own shape on the icon for each state, so you do not need to tell colors apart.
- A left click on the icon opens the menu, as a right click does.
- The welcome window now says that on Windows 11 the icon may be hidden under **^** next to the clock.
- Opening Dongleless while it is already running shows a notification that tells you where to find it.
- Each release also offers the setup as `Dongleless-Setup.exe`, a name that stays the same between versions.

### Changed

- Dongleless uses less of your PC once Lovense Connect is ready.
- Lovense Connect is now asked to close normally before it is forced to.
- Updates are checked through Windows' own internet settings, including your proxy. A failed check is tried again after a few minutes.
- Updating keeps the folder you installed Dongleless in, and the setup picks your Windows language when it can.
- The setup now tells you clearly when your PC is not supported. Windows on Arm is not supported.
- The log says more about what went wrong, which helps when you report a problem.

### Fixed

- Dongleless no longer needs the Visual C++ runtime to be installed.
- The icon is added again if Windows refused it the first time.
- One Lovense Connect window that fails no longer stops the others from being unlocked.
- Uninstalling no longer leaves program files behind while Dongleless is still closing.
- `--version` and `--help` now show their answer in the window you run them from.

Earlier versions are described on the [releases page](https://github.com/aeternus-oss/dongleless/releases).

[Unreleased]: https://github.com/aeternus-oss/dongleless/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/aeternus-oss/dongleless/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/aeternus-oss/dongleless/compare/v0.5.0...v0.6.0
