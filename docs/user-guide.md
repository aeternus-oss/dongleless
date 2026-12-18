English | [Español](user-guide.es.md)

# Dongleless user guide

Everything about installing and using Dongleless. For an overview, requirements and risks, read the [README](../README.md).

Lovense Connect for Windows can already reach toys over the PC's own Bluetooth, but it hides that behind a check for its USB dongle: without one, it shows "Checking for Lovense USB Bluetooth Adapter" and goes no further. Dongleless unlocks Connect in its memory while it runs. It restarts Connect once with a debugging port, then keeps doing three things: it chooses Bluetooth mode, tells Connect a dongle is connected (`D:107:AABBCCDDEEFF`) and hides the adapter check and the dongle update prompt. Connect then searches for toys over Bluetooth as usual. Dongleless looks at Connect every second until the icon says **Ready**, then every 5 seconds, and runs in Windows' efficiency mode, so it uses very little of your PC.

There is no driver, no virtual serial port and no fake dongle: Dongleless only talks to Connect through that debugging port.

Connect's Bluetooth mode has two gaps on Windows, which Dongleless fills while Connect runs: the switch on a toy card searches for the toy over Bluetooth, and the card shows whether the toy is connected.

Dongleless never changes Lovense's files or shortcuts, and never sends commands to your toys. Connect does all of that, as usual.

## Install

1. Download `Dongleless-Setup-<version>.exe` from the [Releases](https://github.com/aeternus-oss/dongleless/releases) page.
2. Run it and choose its language. The setup is an [Inno Setup](https://jrsoftware.org/isinfo.php) wizard. It installs Dongleless for your user only, by default in `%LOCALAPPDATA%\Programs\Dongleless`, so Windows does not ask for administrator permission. You can choose another folder.
3. If Windows shows a blue **Windows protected your PC** window (SmartScreen), choose **More info**, then **Run anyway**. The setup is not code-signed, so Windows does not know its publisher yet. Only do this with a file you downloaded from this repository's Releases page. If you want to be extra sure, you can [check the download](#check-the-download).
4. The setup offers a desktop shortcut and starting Dongleless each time you sign in to Windows; both are checked. It adds **Dongleless** to the Start menu and installs no driver.
5. On the last page, leave **Open Dongleless** checked. A welcome window tells you that Dongleless runs next to the clock, that on Windows 11 its icon may be hidden under **^**, and that you can now open Lovense Connect. It appears only after this install, not after an update or at sign-in.

### Upgrading from 0.4 or earlier

Dongleless 0.4 and earlier used another installer, which put the program in `C:\Program Files\Dongleless` and started it for every user at sign-in. When the setup finds that old version, it runs its uninstaller first, which asks for administrator permission. If you refuse, the setup stops and installs nothing, so two copies of Dongleless never start at sign-in.

### Upgrading from 0.2

Dongleless 0.2 installed the com0com virtual serial port driver and a pair of virtual ports. Dongleless [0.4](https://github.com/aeternus-oss/dongleless/releases/tag/v0.4.0) removes them when it is installed over 0.2, but only if the Dongleless installer put them there; a com0com you installed yourself stays as it was. If you still have 0.2, install 0.4 over it first, then uninstall 0.4 and install this version. Dongleless works without the driver either way.

## Updates

Dongleless checks this repository's [Releases](https://github.com/aeternus-oss/dongleless/releases) about 90 seconds after it starts, and then every 6 hours. If a check fails, for example because the internet is not connected yet, it tries again after 1, 5, 15 and 60 minutes, and then goes back to every 6 hours. It uses Windows' own internet settings, including your proxy if you have one. When a newer version exists, click the icon: the menu shows **Update available: install it and restart**. Nothing is downloaded until you choose it. Then Dongleless downloads the new setup into `%LOCALAPPDATA%\Dongleless` and checks it against the release's minisign public key and version before it runs anything. A setup that does not match the key, or that was made for another version, is deleted and never runs; the icon keeps working and offers the update again. A setup that matches runs with a progress window and asks nothing: it closes Dongleless and Lovense Connect, installs the update and starts Dongleless again.

## Use

1. Unplug the real Lovense dongle if you have one.
2. Open Lovense Connect as you always do. Dongleless closes it and opens it again once, with a debugging port, so it can unlock it. This is expected.
3. When the Dongleless icon next to the clock says **Ready**, choose **Add Toy(s)** in Connect. Connect searches over Bluetooth.

### The icon

The Dongleless icon is next to the clock: a pink square with a white dot and wave lines on each side, like a Bluetooth signal. On Windows 11 it may be hidden under **^** next to the clock; click **^** to see it, and drag it onto the taskbar to keep it always visible.

A small badge on the icon shows its state. Each state has its own shape, so you do not need to tell colors apart. Hover over the icon to read the message, or click it (left or right button) to open its menu, which shows the same message.

| Badge | Icon says | What to do |
| --- | --- | --- |
| Check mark | Ready | In Lovense Connect, choose Add Toy(s). |
| Hourglass | Waiting for Lovense Connect | Open Lovense Connect and wait a few seconds. |
| Dash | Lovense Connect is not installed | Install Lovense Connect, then open it. |
| Cross | Something went wrong | Close Lovense Connect, wait a few seconds and open it again. |

If you open Dongleless again while it is already running, for example from the Start menu, no second icon appears. The icon shows a notification that says Dongleless is already running and where to find it: next to the clock or under **^**.

To stop, click the icon and choose **Quit**. Dongleless closes Lovense Connect first, so your toys disconnect, then exits. It starts again the next time you sign in, or from **Dongleless** in the Start menu.

### Lovense Cam Extension

The Lovense Cam Extension for the browser asks Connect, through Connect's local API, whether an adapter is plugged in. Once Dongleless has unlocked Connect, that API reports the dongle identity above, so the extension's **Toy Status** shows the connected toy. To check it, open Connect under Dongleless, connect your toy, then open the extension: Toy Status should show the toy.

**Known limit:** Dongleless only fills in the adapter identity. If the extension checks anything else that only a real dongle provides, it may still say no adapter is connected. This check is done by hand, not by the tests, so a Connect or extension update can change the result.

## Languages

Dongleless speaks English, Spanish, Brazilian Portuguese, Russian, French, German, Japanese, Italian, Polish, Korean, Simplified Chinese and Romanian. English and Spanish are written by hand; the others are machine-translated, and corrections are welcome.

The icon follows your Windows display languages, in the order Windows lists them: first the exact language (`pt-BR`), then the base language (`pt`), then another variant of the same language (Portuguese from Portugal gets Brazilian Portuguese). Chinese from China or Singapore, or any Simplified Chinese, gets Simplified Chinese; other Chinese variants are skipped. If nothing matches, it uses English. A sentence missing from a translation is shown in English.
The setup asks for its language when it starts and shows every page in the language you choose.

To change the icon's language, click the icon, open **Language** and pick one. The menu, the icon's message and its notifications change at once. **Same as Windows** goes back to following your Windows display languages.

## Commands

Dongleless installs to `%LOCALAPPDATA%\Programs\Dongleless` unless you chose another folder. Besides starting the icon, `Dongleless.exe` takes these commands. It is a windowed program, so from PowerShell run it with `Start-Process -Wait` to see its exit code:

```powershell
(Start-Process "$env:LOCALAPPDATA\Programs\Dongleless\Dongleless.exe" -ArgumentList "inspect-connect" -Wait -PassThru).ExitCode
```

| Command | What it does |
| --- | --- |
| `inspect-connect` | Writes `%LOCALAPPDATA%\Dongleless\connect-inspection.json`, which describes how Lovense Connect is built and where it reaches the dongle. It only reads: it never changes, restarts or closes Connect. Run it while Connect runs under Dongleless, and attach the file when you report that Connect changed. |
| `--quit` | Closes a running Dongleless icon and a Lovense Connect left with its debugging port, as **Quit** does. The setup and the uninstaller use it. |

## Uninstall

Open **Settings > Apps > Installed apps**, find **Dongleless** and choose **Uninstall**.

This stops Dongleless and removes the program, its shortcuts and the sign-in entry. It keeps `%LOCALAPPDATA%\Dongleless`, which holds the log; delete that folder yourself if you want it gone. If Lovense Connect is still running with the debugging port Dongleless opened, the uninstall closes it, as **Quit** does, so your toys disconnect; the next time you open Connect it starts normally. A Connect without a debugging port is left alone.

## Check the download

You do not need this to install Dongleless. Use it if you want to confirm that your file is the one this repository published. Download `SHA256SUMS` from the same [release](https://github.com/aeternus-oss/dongleless/releases).

Each release lists `SHA256SUMS`, the SHA-256 checksums of the setup, of its minisign file `Dongleless-Setup-<version>.exe.minisig` and of `dongleless-<version>.spdx.json`, the SPDX software bill of materials of the source tree and its locked Rust crates. To check the setup against it, in PowerShell, in the folder where you saved both files:

```powershell
(Get-FileHash .\Dongleless-Setup-<version>.exe -Algorithm SHA256).Hash
Get-Content .\SHA256SUMS
```

The two hashes must be the same (letter case does not matter). On Linux or macOS, `sha256sum -c SHA256SUMS --ignore-missing` checks it for you.

Releases built while this repository is public also have a build provenance attestation, which proves the setup was built by this repository's workflow. GitHub offers attestations to private repositories only on Enterprise Cloud, so releases built while the repository was private have none; for those, `SHA256SUMS` is the only check. When a release has one, check it with the [GitHub CLI](https://cli.github.com/):

```
gh attestation verify Dongleless-Setup-<version>.exe --repo aeternus-oss/dongleless
```

The update check uses the `.minisig` file with this public key, which you can also use yourself with a [minisign](https://jedisct1.github.io/minisign/) release that reads post-quantum keys:

```
minisign -Vm Dongleless-Setup-<version>.exe -P U0y0xTOCa+O/8DU+sr4RJsteUe6O2BymzSygsJkGm+6Ajeh7omIOujWQ
```

Its trusted comment must be `version:<version>`, the version of the release.

## Report a problem

If something fails, the log is in `%LOCALAPPDATA%\Dongleless\dongleless.log`. Attach it when you report a problem.

Then open an [issue](https://github.com/aeternus-oss/dongleless/issues/new/choose) and pick a form. Never report a vulnerability in public: follow the [security policy](../SECURITY.md).
