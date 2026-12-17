English | [Español](README.es.md)

# Dongleless

Use Lovense Connect on Windows with your PC's own Bluetooth, without the Lovense USB dongle.

Dongleless is an independent project. It is not affiliated with, endorsed by or supported by Lovense. "Lovense" and "Lovense Connect" are names of their owner, used here only to say which program Dongleless works with.

## How it works

Lovense Connect for Windows can already reach toys over the PC's own Bluetooth, but it hides that behind a check for its USB dongle: without one, it shows "Checking for Lovense USB Bluetooth Adapter" and goes no further. Dongleless unlocks Connect in its memory while it runs. It restarts Connect once with a debugging port, then, each second, chooses Bluetooth mode, tells Connect a dongle is connected (`D:107:AABBCCDDEEFF`), and hides the adapter check and the dongle update prompt. Connect then searches for toys over Bluetooth as usual.

There is no driver, no virtual serial port and no fake dongle: Dongleless only talks to Connect through that debugging port.

Connect's Bluetooth mode has two gaps on Windows, which Dongleless fills while Connect runs: the switch on a toy card searches for the toy over Bluetooth, and the card shows whether the toy is connected.

Dongleless never changes Lovense's files or shortcuts, and never sends commands to your toys. Connect does all of that, as usual.

## Requirements

- Windows 10 or 11, 64-bit (x64). Windows on Arm is not supported.
- Bluetooth on the PC, turned on.
- [Lovense Connect](https://www.lovense.com/) for Windows, installed for your user.

## Install

1. Download `Dongleless-win-Setup.exe` and `SHA256SUMS` from the [Releases](../../releases) page, and [check the download](#check-the-download).
2. Open the setup. It installs Dongleless for your user only, in `%LOCALAPPDATA%\Dongleless`, so Windows does not ask for administrator permission.
3. If Windows shows a blue **Windows protected your PC** window (SmartScreen), choose **More info**, then **Run anyway**. The setup is not code-signed, so Windows does not know its publisher yet. Only do this with a file you downloaded from this repository's Releases page.
4. The setup needs no answers: it installs Dongleless, adds **Dongleless** to the Start menu and starts the icon. Dongleless then starts by itself each time you sign in to Windows. It installs no driver.

### Updates

Dongleless checks this repository's [Releases](../../releases) when it starts and every 6 hours. When a newer version exists, right-click the icon: the menu shows **Update available: install it and restart**. Nothing is downloaded until you choose it. Then Dongleless downloads the update, closes Lovense Connect, installs the update and starts again. If the check fails, for example without internet, nothing changes and it tries again later.

### Upgrading from 0.4 or earlier

Dongleless 0.4 and earlier used another installer, which put the program in `C:\Program Files\Dongleless` and started it for every user at sign-in. This version cannot replace it. Uninstall the old version once, in **Settings > Apps > Installed apps**, before you install this one. Otherwise two copies of Dongleless start each time you sign in.

### Upgrading from 0.2

Dongleless 0.2 installed the com0com virtual serial port driver and a pair of virtual ports. Dongleless 0.4 removes them when it is installed over 0.2, but only if the Dongleless installer put them there; a com0com you installed yourself stays as it was. If you still have 0.2, install 0.4 over it first, then uninstall 0.4 and install this version. Dongleless works without the driver either way.

## Use

1. Unplug the real Lovense dongle if you have one.
2. Open Lovense Connect as you always do. Dongleless closes it and opens it again once, with a debugging port, so it can unlock it. This is expected.
3. When the Dongleless icon next to the clock says **Ready**, choose **Add Toy(s)** in Connect. Connect searches over Bluetooth.

The icon tells you what is happening. Hover over it, or click it, to read the message:

| Icon says | What to do |
| --- | --- |
| Ready | In Lovense Connect, choose Add Toy(s). |
| Waiting for Lovense Connect | Open Lovense Connect and wait a few seconds. |
| Lovense Connect is not installed | Install Lovense Connect, then open it. |
| Something went wrong | Close Lovense Connect, wait a few seconds and open it again. |

To stop, right-click the icon and choose **Quit**. Dongleless closes Lovense Connect first, so your toys disconnect, then exits. It starts again the next time you sign in, or from **Dongleless** in the Start menu.

### Lovense Cam Extension

The Lovense Cam Extension for the browser asks Connect, through Connect's local API, whether an adapter is plugged in. Once Dongleless has unlocked Connect, that API reports the dongle identity above, so the extension's **Toy Status** shows the connected toy. To check it, open Connect under Dongleless, connect your toy, then open the extension: Toy Status should show the toy.

**Known limit:** Dongleless only fills in the adapter identity. If the extension checks anything else that only a real dongle provides, it may still say no adapter is connected. This check is done by hand, not by the tests, so a Connect or extension update can change the result.

## Languages

Dongleless speaks English, Spanish, Brazilian Portuguese, Russian, French, German, Japanese, Italian, Polish, Korean, Simplified Chinese and Romanian. English and Spanish are written by hand; the others are machine-translated, and corrections are welcome.

The icon follows your Windows display languages, in the order Windows lists them: first the exact language (`pt-BR`), then the base language (`pt`), then another variant of the same language (Portuguese from Portugal gets Brazilian Portuguese). Chinese from China or Singapore, or any Simplified Chinese, gets Simplified Chinese; other Chinese variants are skipped. If nothing matches, it uses English. A sentence missing from a translation is shown in English.
The setup shows no questions, and its error messages are in English only.

If something fails, the log is in `%LOCALAPPDATA%\Dongleless\dongleless.log`. Attach it when you report a problem.

## Commands

Dongleless installs to `%LOCALAPPDATA%\Dongleless`, with the program itself in its `current` folder. Besides starting the icon, `Dongleless.exe` takes these commands. It is a windowed program, so from PowerShell run it with `Start-Process -Wait` to see its exit code:

```powershell
(Start-Process "$env:LOCALAPPDATA\Dongleless\current\Dongleless.exe" -ArgumentList "inspect-connect" -Wait -PassThru).ExitCode
```

| Command | What it does |
| --- | --- |
| `inspect-connect` | Writes `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, which describes how Lovense Connect is built and where it reaches the dongle. It only reads: it never changes, restarts or closes Connect. Run it while Connect runs under Dongleless, and attach the file when you report that Connect changed. |

## Check the download

Each release lists `SHA256SUMS`, the SHA-256 checksums of the setup, of the update packages and of `dongleless-<version>.spdx.json`, the SPDX software bill of materials of the source tree and its locked Rust crates. Always check the setup against it before you run it. In PowerShell, in the folder where you saved both files:

```powershell
(Get-FileHash .\Dongleless-win-Setup.exe -Algorithm SHA256).Hash
Get-Content .\SHA256SUMS
```

The two hashes must be the same (letter case does not matter). On Linux or macOS, `sha256sum -c SHA256SUMS --ignore-missing` checks it for you.

Releases built while this repository is public also have a build provenance attestation, which proves the setup was built by this repository's workflow. GitHub offers attestations to private repositories only on Enterprise Cloud, so releases built while the repository was private have none; for those, `SHA256SUMS` is the only check. When a release has one, check it with the [GitHub CLI](https://cli.github.com/):

```
gh attestation verify Dongleless-win-Setup.exe --repo aeternus-oss/dongleless
```

## Uninstall

Open **Settings > Apps > Installed apps**, find **Dongleless** and choose **Uninstall**.

This removes the sign-in entry, stops Dongleless and removes the program and its Start menu entry. If Lovense Connect is still running with the debugging port Dongleless opened, the uninstall closes it, as **Quit** does, so your toys disconnect; the next time you open Connect it starts normally. A Connect that Dongleless did not restart is left alone.

## Risks

**Lovense Connect runs with a debugging port while Dongleless is on.** To switch Connect to Bluetooth, Dongleless restarts it with a remote debugging port, which lets programs on the same PC control Connect. The port listens only on your own PC (127.0.0.1), never on the network, and its number changes each time. Any program already running on your PC could still use it while Connect is open. Dongleless itself only uses it to unlock Connect: to choose Bluetooth, report the dongle identity, repair the toy cards and hide the dongle prompts. If that is not acceptable on your PC, do not use Dongleless.

**It can stop working after a Lovense Connect update.** Dongleless depends on how Connect works inside today. It looks for the parts it needs instead of trusting a version number, and if they are gone the icon says something went wrong, but an update may still break it.

## Code signing policy

Roles: the maintainer of this repository is the author, the reviewer and the approver of every change. Every change reaches `main` through a pull request that passes the `zizmor`, `build` and `secrets` checks, and no one can force-push to `main` or delete it. Releases are built only by `.github/workflows/build.yml` from a `v*` tag, never on a personal computer.

Dongleless releases carry no code signature today. Check each download as described in [Check the download](#check-the-download).

Privacy: Dongleless collects no data; it only talks to Lovense Connect on 127.0.0.1 and to GitHub to check for and download updates. It reaches GitHub only at `api.github.com`, `github.com` and `*.githubusercontent.com`, has no telemetry and opens no other connection.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

Dongleless is released under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the bundled components, with links to their source code.

## For developers

Dongleless is one Rust program, `Dongleless.exe`, with its code in `src/`. `cargo build --release --target x86_64-pc-windows-msvc` builds it; with no command it starts the tray program, `inspect-connect` writes the inspection report described in [Commands](#commands), and `--version` prints its version. `.github/workflows/build.yml` builds the program on a Windows runner with Cargo and packs it with [Velopack](https://velopack.io/)'s `vpk pack` into the setup, the full and delta update packages and `releases.win.json`, the feed the update check reads; on pull requests as an artifact, and on `v*` tags as release assets. The program calls `VelopackApp::build().run()` first in `main`, which runs the install and uninstall hooks that add and remove the `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` entry; the update check lives in `src/update.rs`. The build fails when `Dongleless.exe` is larger than 6 MiB.

The tests use fakes, so they run on Linux too; the tests that run the unlock in a fake Connect page also need `node`, and pass without running it when `node` is missing. Before a pull request, run:

```
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --check
cargo audit
```

The build tasks live in the `xtask` crate, such as `cargo run -p xtask -- size-gate <file>`. `THIRD_PARTY_NOTICES.md` is generated by [cargo-about](https://github.com/EmbarkStudios/cargo-about) from `about.toml` and `about.hbs`; after changing a dependency, regenerate it and commit it, since the build fails while it is stale:

```
cargo about generate --locked about.hbs -o THIRD_PARTY_NOTICES.md
```

### Translations

Each language has a folder in `locales/` named by its tag (`en`, `pt-BR`, `zh-Hans`, ...) with the [Fluent](https://projectfluent.org/) file `tray.ftl` for the icon. English is the reference: every file has the same keys and the same placeables as `en`, and each text fits in 127 characters. Machine-translated files start with `# Machine-translated. Corrections welcome.` The tests check all of this. The program embeds the `tray.ftl` files when it is built.
