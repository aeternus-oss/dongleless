English | [Español](README.es.md)

# Dongleless

Use Lovense Connect on Windows with your PC's own Bluetooth, without the Lovense USB dongle.

Dongleless is an independent project. It is not affiliated with, endorsed by or supported by Lovense. "Lovense" and "Lovense Connect" are names of their owner, used here only to say which program Dongleless works with.

## How it works

Lovense Connect for Windows looks for its USB dongle on the PC's serial ports. Dongleless creates a pair of virtual serial ports with the com0com driver and answers on one of them as the dongle would, so Connect finishes starting up. It then tells Connect to search for toys over the PC's Bluetooth instead of through the dongle.

Connect's Bluetooth mode has two gaps on Windows, which Dongleless fills while Connect runs: the switch on a toy card searches for the toy over Bluetooth, and the card shows whether the toy is connected.

Dongleless never changes Lovense's files or shortcuts, and never sends commands to your toys. Connect does all of that, as usual.

## Requirements

- Windows 10 or 11, 64-bit (x64). Windows on Arm is not supported.
- Bluetooth on the PC, turned on.
- [Lovense Connect](https://www.lovense.com/) for Windows, installed for your user.
- An administrator account, once, to install.

## Install

1. Download `Dongleless-Setup-<version>.exe` and `SHA256SUMS` from the [Releases](../../releases) page, and [check the download](#check-the-download).
2. Open the installer. Windows asks for administrator permission: choose **Yes**.
3. If Windows shows a blue **Windows protected your PC** window (SmartScreen), choose **More info**, then **Run anyway**. The installer is not code-signed, so Windows does not know its publisher yet. Only do this with a file you downloaded from this repository's Releases page.
4. Follow the installer. It installs:
   - Dongleless, which starts by itself each time you sign in to Windows.
   - The com0com virtual serial port driver, version 2.2.2.0, if it is not installed already.
   - A pair of virtual ports on two free COM numbers.
5. Windows may ask whether to install device software from **Steven William Hatchett**. That is the publisher who signed this com0com driver. Choose **Install**.
6. At the end, leave **Launch Dongleless** checked and choose **Finish**.

Before it installs com0com, the installer runs `Dongleless.exe setup check`. If Windows on this PC enforces a driver policy that does not allow com0com, the installer says so and installs neither com0com nor the port pair. Dongleless cannot work on that PC; see [Risks](#risks).

Run the installer again at any time to repair the ports. Running it twice changes nothing that is already in place.

## Use

1. Unplug the real Lovense dongle if you have one.
2. Open Lovense Connect as you always do. The first time, Dongleless closes it and opens it again once, so it can talk to it. This is expected.
3. When the Dongleless icon next to the clock says **Ready**, choose **Add Toy(s)** in Connect. Connect searches over Bluetooth.

The icon tells you what is happening. Hover over it, or click it, to read the message:

| Icon says | What to do |
| --- | --- |
| Ready | In Lovense Connect, choose Add Toy(s). |
| Waiting for Lovense Connect | Open Lovense Connect and wait a few seconds. |
| Lovense Connect is not installed | Install Lovense Connect, then open it. |
| Windows blocked the com0com driver | Restart the PC. If it stays, Dongleless cannot work on this PC. See [Risks](#risks). |
| The virtual port is missing | Run the Dongleless installer again. |
| Something went wrong | Close Lovense Connect, wait a few seconds and open it again. |

To stop, right-click the icon and choose **Quit**. Dongleless closes Lovense Connect first, so your toys disconnect, then exits. It starts again the next time you sign in, or from **Dongleless** in the Start menu.

## Languages

Dongleless speaks English, Spanish, Brazilian Portuguese, Russian, French, German, Japanese, Italian, Polish, Korean, Simplified Chinese and Romanian. English and Spanish are written by hand; the others are machine-translated, and corrections are welcome.

- **The icon** follows your Windows display languages, in the order Windows lists them: first the exact language (`pt-BR`), then the base language (`pt`), then another variant of the same language (Portuguese from Portugal gets Brazilian Portuguese). Chinese from China or Singapore, or any Simplified Chinese, gets Simplified Chinese; other Chinese variants are skipped. If nothing matches, it uses English. A sentence missing from a translation is shown in English.
- **The installer** uses the same languages, except Romanian, which Inno Setup does not translate officially: on a Romanian Windows it runs in English. If none of its languages matches your Windows display language, it asks which one to use. When you run it again, it keeps the language you chose the first time.

If something fails, the log is in `%LOCALAPPDATA%\Dongleless\dongleless.log`. Attach it when you report a problem.

## Commands

Dongleless installs to `C:\Program Files\Dongleless`. Besides starting the icon, `Dongleless.exe` takes these commands. It is a windowed program, so from PowerShell run it with `Start-Process -Wait` to see its exit code:

```powershell
(Start-Process "$env:ProgramFiles\Dongleless\Dongleless.exe" -ArgumentList "setup", "check" -Wait -PassThru).ExitCode
```

| Command | What it does |
| --- | --- |
| `setup check` | Exits with 3 when `citool -lp -json` shows that Windows enforces a driver policy and com0com is not working, and with 0 otherwise. The installer runs it before installing com0com. It changes nothing. |
| `inspect-connect` | Writes `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, which describes how Lovense Connect is built and where it reaches the dongle. It only reads: it never changes, restarts or closes Connect. Run it while Connect runs under Dongleless, and attach the file when you report that Connect changed. |

## Check the download

Each release lists `SHA256SUMS`, the SHA-256 checksums of the installer and of `dongleless-<version>.spdx.json`, the SPDX software bill of materials of the build environment. Always check the installer against it before you run it. In PowerShell, in the folder where you saved both files:

```powershell
(Get-FileHash .\Dongleless-Setup-<version>.exe -Algorithm SHA256).Hash
Get-Content .\SHA256SUMS
```

The two hashes must be the same (letter case does not matter). On Linux or macOS, `sha256sum -c SHA256SUMS --ignore-missing` checks it for you.

Releases built while this repository is public also have a build provenance attestation, which proves the installer was built by this repository's workflow. GitHub offers attestations to private repositories only on Enterprise Cloud, so releases built while the repository was private have none; for those, `SHA256SUMS` is the only check. When a release has one, check it with the [GitHub CLI](https://cli.github.com/):

```
gh attestation verify Dongleless-Setup-<version>.exe --repo aeternus-oss/dongleless
```

## Uninstall

Open **Settings > Apps > Installed apps**, find **Dongleless** and choose **Uninstall**.

This stops Dongleless, removes the program, its sign-in entry and the port pair it created. It removes com0com only if the Dongleless installer installed it. If you had com0com before, it stays as it was. Lovense Connect is not touched.

## Risks

**The com0com driver may be blocked by Windows.** com0com is a kernel driver. The 2.2.2.0 build Dongleless installs is signed with a certificate from 2010, under Microsoft's old cross-signing program. Windows 11 24H2 and later are removing trust in such drivers unless Microsoft allows them, and whether com0com is allowed is not documented. If Windows blocks it, or enforces a driver policy that does not allow it, the installer and the icon say so, and Dongleless cannot work on that PC. Do not turn off Windows security features to work around it: that weakens the security of the whole PC. Uninstall Dongleless instead.

Sources: [Kernel-mode code signing policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-), [Removing trust for the cross-signed driver program](https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818).

**Lovense Connect runs with a debugging port while Dongleless is on.** To switch Connect to Bluetooth, Dongleless restarts it with a remote debugging port, which lets programs on the same PC control Connect. The port listens only on your own PC (127.0.0.1), never on the network, and its number changes each time. Any program already running on your PC could still use it while Connect is open. Dongleless itself only uses it to choose Bluetooth. If that is not acceptable on your PC, do not use Dongleless.

**It can stop working after a Lovense Connect update.** Dongleless depends on how Connect behaves today. An update may change that.

## License

Dongleless is released under the [MIT License](LICENSE). com0com is free software under the GNU General Public License, version 2; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for it and the other bundled components, with links to their source code.

## For developers

The program lives in `dongleless/`; `python -m dongleless` starts the tray program and `python -m dongleless setup install|uninstall` creates or removes the port pair (exit code 3 means Windows blocked the driver); `setup check` and `inspect-connect` are described in [Commands](#commands). The installer script is `installer/dongleless.iss`; `.github/workflows/build.yml` builds it on a Windows runner with PyInstaller and Inno Setup, on pull requests (as an artifact) and on `v*` tags (as a release asset).

```
uv run --with pytest --with pyserial pytest -q
uvx ruff check .
```

### Translations

Each language has a folder in `locales/` named by its tag (`en`, `pt-BR`, `zh-Hans`, ...) with two [Fluent](https://projectfluent.org/) files: `tray.ftl` for the icon and `installer.ftl` for the installer's own messages. English is the reference: every file has the same keys and the same placeables (`{ $code }`, `{ $log }`) as `en`, tray texts fit in 127 characters, and in `installer.ftl` `\n` starts a new line. Machine-translated files start with `# Machine-translated. Corrections welcome.` The tests check all of this.

The installer does not read the `.ftl` files itself: `installer/generate_messages.py` writes them into `installer/messages.iss`, which `installer/dongleless.iss` includes. After changing an `installer.ftl`, regenerate it and commit both; the tests fail while it is stale:

```
uv run installer/generate_messages.py
```

Only languages with an official Inno Setup 7 translation go into the installer, listed in `OFFICIAL_INNO_LANGUAGES` in that script.

### Detection probe

`sniff.py` stands in for the dongle on a com0com port pair, records everything Lovense Connect sends and replies only enough to keep it talking. It does not reach any toy. It needs a port pair whose Connect side is in the `Ports` class, which `python -m dongleless setup install` creates and records in `%PROGRAMDATA%\Dongleless\ports.json`. Quit Dongleless first, since it holds the program side, then pass that side (`program_side`) to the probe:

```
uv run sniff.py --port COM11
```

| Option | Effect |
| --- | --- |
| `--port COM21` | Listen on another port instead of `COM11` |
| `--log PATH` | Write the log somewhere else. The default is `sniff.log` in the current folder, appended to on each run |
| `--listen-only` | Record without ever replying |

Press **Ctrl+C** to stop. It prints the bytes received, the `func` values seen, a verdict and the log path:

| Verdict | Meaning |
| --- | --- |
| `nothing received` | Connect never wrote to the port. Check the pair and that the probe is on its other end, then restart Connect |
| `data received, but no DeviceType; request` | Something wrote to the port but never asked for the dongle. Keep the log |
| `Connect asked for the dongle` | Connect sent `DeviceType;` but no JSON request followed the reply. Expected with `--listen-only` |
| `Connect accepted the dongle` | Connect sent a JSON request after the `D:` reply, so it treats the probe as a dongle |

### Protocol notes

Observed in Lovense Connect 1.9.11, read for interoperability, and in the dongle support of [Buttplug](https://github.com/buttplugio/buttplug) (BSD-3).

- Connect tries every serial port, with no VID/PID filter, at 115200 8N1 and writes `DeviceType;\r\n`.
- It accepts as a dongle a reply starting with `D:` (current dongle) or `A:`, `B:`, `C:` (old one).
- It asks its server whether the version in the `DeviceType;` reply (the second field) has a firmware update. Version 99 is offered firmware 107; 107 is offered nothing, so the probe reports it. If Lovense releases newer firmware, raise the number. With an older version Connect sends `{"type":"usb","func":"DFU"}`, shows "Your dongle's drivers are being updated" and writes binary data to the port. With the probe there is no hardware to flash; let it time out.
- JSON messages are newline separated: `usb` (`init`, `search`, `stopSearch`) and `toy` (`search`, `stopSearch`, `statuss`, `command`).

The probe replies with `\r\n`-terminated lines:

| Received | Reply |
| --- | --- |
| `DeviceType;`, also after binary bytes on the same line | `D:107:AABBCCDDEEFF;` |
| JSON `init` | same `type` and `func`, `"result":100` |
| JSON `search` | same `type` and `func`, `"result":205` |
| JSON `stopSearch` | same `type` and `func`, `"result":206` |
| `DFU` and anything else | none |
