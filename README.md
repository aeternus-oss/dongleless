English | [Español](README.es.md)

<div align="center">

<img src="assets/dongleless.svg" width="96" alt="">

# Dongleless

**Use Lovense Connect on Windows without the USB dongle.**

[![Build](https://github.com/aeternus-oss/dongleless/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/aeternus-oss/dongleless/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/aeternus-oss/dongleless)](https://github.com/aeternus-oss/dongleless/releases/latest)
[![License](https://img.shields.io/github/license/aeternus-oss/dongleless)](LICENSE)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/aeternus-oss/dongleless/badge)](https://scorecard.dev/viewer/?uri=github.com/aeternus-oss/dongleless)
[![Total downloads](https://img.shields.io/github/downloads/aeternus-oss/dongleless/total)](https://github.com/aeternus-oss/dongleless/releases)

[Download](https://github.com/aeternus-oss/dongleless/releases/latest) · [User guide](docs/user-guide.md) · [Privacy policy](PRIVACY_POLICY.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md)

</div>

## What it does

Lovense Connect for Windows can already reach toys over your PC's own Bluetooth, but it stops at a check for the Lovense USB dongle. Dongleless unlocks Connect in its memory while it runs, so you can use your toys without the dongle.

- Chooses Bluetooth mode, tells Connect a dongle is connected and hides the adapter check and the dongle update prompt.
- Makes the switch on a toy card search over Bluetooth, and shows on the card whether the toy is connected.
- Installs no driver, no virtual serial port and no fake dongle.
- Never changes Lovense's files or shortcuts, and never sends commands to your toys.
- Shows its state on an icon next to the clock, in 12 languages.
- Checks for updates, and installs one only when you choose it.

## Requirements

- Windows 10 or 11, 64-bit (x64). Windows on Arm is not supported.
- Bluetooth on the PC, turned on.
- [Lovense Connect](https://www.lovense.com/) for Windows, installed for your user.

## Install

1. Download `Dongleless-Setup-<version>.exe` from the [Releases](https://github.com/aeternus-oss/dongleless/releases) page.
2. Run it and choose its language. It installs Dongleless for your user only, so Windows does not ask for administrator permission.
3. If Windows shows a blue **Windows protected your PC** window (SmartScreen), choose **More info**, then **Run anyway**. The setup is not code-signed, so Windows does not know its publisher yet. Only do this with a file you downloaded from this repository's Releases page. If you want to be extra sure, you can [check the download](docs/user-guide.md#check-the-download).
4. On the last page, leave **Open Dongleless** checked.

These instructions describe version 0.7.0. The [user guide](docs/user-guide.md#install) has every detail, including how to upgrade from an older version.

## Use

1. Unplug the real Lovense dongle if you have one.
2. Open Lovense Connect as you always do. Dongleless closes it and opens it again once. This is expected.
3. When the Dongleless icon next to the clock says **Ready**, choose **Add Toy(s)** in Connect.

The [icon table](docs/user-guide.md#the-icon) says what each state means and what to do.

## Risks

**Lovense Connect runs with a debugging port while Dongleless is on.** To switch Connect to Bluetooth, Dongleless restarts it with a remote debugging port, which lets programs on the same PC control Connect. The port listens only on your own PC (127.0.0.1), never on the network, and its number changes each time. Any program already running on your PC could still use it while Connect is open. Dongleless itself only uses it to unlock Connect: to choose Bluetooth, report the dongle identity, repair the toy cards and hide the dongle prompts. If that is not acceptable on your PC, do not use Dongleless.

**It can stop working after a Lovense Connect update.** Dongleless depends on how Connect works inside today. It looks for the parts it needs instead of trusting a version number, and if they are gone the icon says something went wrong, but an update may still break it.

## Documentation

The [user guide](docs/user-guide.md) covers:

- [Installing and upgrading](docs/user-guide.md#install) and [updates](docs/user-guide.md#updates)
- [Using Dongleless](docs/user-guide.md#use), [the icon](docs/user-guide.md#the-icon) and the [Lovense Cam Extension](docs/user-guide.md#lovense-cam-extension)
- [Languages](docs/user-guide.md#languages), [commands](docs/user-guide.md#commands) and [uninstalling](docs/user-guide.md#uninstall)
- [Checking the download](docs/user-guide.md#check-the-download) and [reporting a problem](docs/user-guide.md#report-a-problem)

## Code signing policy

Roles: the maintainer of this repository is the author, the reviewer and the approver of every change. Every change reaches `main` through a pull request that passes the `zizmor`, `build` and `secrets` checks, and no one can force-push to `main` or delete it. Releases are built only by `.github/workflows/build.yml` from a `v*` tag, never on a personal computer.

Dongleless releases carry no code signature today. You can check a download as described in [Check the download](docs/user-guide.md#check-the-download).

Privacy: Dongleless collects no data; it only talks to Lovense Connect on 127.0.0.1 and to GitHub to check for and download updates. It reaches GitHub only at `api.github.com`, `github.com` and `*.githubusercontent.com`, has no telemetry and opens no other connection. See the [privacy policy](PRIVACY_POLICY.md).

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Contributing

Help is welcome. [CONTRIBUTING](CONTRIBUTING.md) explains how to report a problem, build the program, translate it and open a pull request.

## License

Dongleless is released under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the bundled components, with links to their source code.

---

Dongleless is an independent project. It is not affiliated with, endorsed by or supported by Lovense. "Lovense" and "Lovense Connect" are names of their owner, used here only to say which program Dongleless works with.
