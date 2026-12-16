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

1. Download `Dongleless-Setup-<version>.exe` from the [Releases](../../releases) page.
2. Open it. Windows asks for administrator permission: choose **Yes**.
3. If Windows shows a blue **Windows protected your PC** window (SmartScreen), choose **More info**, then **Run anyway**. The installer is not code-signed, so Windows does not know its publisher yet. Only do this with a file you downloaded from this repository's Releases page.
4. Follow the installer. It installs:
   - Dongleless, which starts by itself each time you sign in to Windows.
   - The com0com virtual serial port driver, version 2.2.2.0, if it is not installed already.
   - A pair of virtual ports on two free COM numbers.
5. Windows may ask whether to install device software from **Steven William Hatchett**. That is the publisher who signed this com0com driver. Choose **Install**.
6. At the end, leave **Start Dongleless now** checked and choose **Finish**.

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

Messages follow the Windows display language: Spanish if Windows is in Spanish, English otherwise.

If something fails, the log is in `%LOCALAPPDATA%\Dongleless\dongleless.log`. Attach it when you report a problem.

## Uninstall

Open **Settings > Apps > Installed apps**, find **Dongleless** and choose **Uninstall**.

This stops Dongleless, removes the program, its sign-in entry and the port pair it created. It removes com0com only if the Dongleless installer installed it. If you had com0com before, it stays as it was. Lovense Connect is not touched.

## Risks

**The com0com driver may be blocked by Windows.** com0com is a kernel driver. The 2.2.2.0 build Dongleless installs is signed with a certificate from 2010, under Microsoft's old cross-signing program. Windows 11 24H2 and later are removing trust in such drivers unless Microsoft allows them, and whether com0com is allowed is not documented. If Windows blocks it, the installer and the icon say so, and Dongleless cannot work on that PC. Do not turn off Windows security features to work around it: that weakens the security of the whole PC. Uninstall Dongleless instead.

Sources: [Kernel-mode code signing policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-), [Removing trust for the cross-signed driver program](https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818).

**Lovense Connect runs with a debugging port while Dongleless is on.** To switch Connect to Bluetooth, Dongleless restarts it with a remote debugging port, which lets programs on the same PC control Connect. The port listens only on your own PC (127.0.0.1), never on the network, and its number changes each time. Any program already running on your PC could still use it while Connect is open. Dongleless itself only uses it to choose Bluetooth. If that is not acceptable on your PC, do not use Dongleless.

**It can stop working after a Lovense Connect update.** Dongleless depends on how Connect behaves today. An update may change that.

## License

Dongleless is released under the [MIT License](LICENSE). com0com is free software under the GNU General Public License, version 2; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for it and the other bundled components, with links to their source code.

## For developers

The program lives in `dongleless/`; `python -m dongleless` starts the tray program and `python -m dongleless setup install|uninstall` creates or removes the port pair (exit code 3 means Windows blocked the driver). The installer script is `installer/dongleless.iss`; `.github/workflows/build.yml` builds it on a Windows runner with PyInstaller and Inno Setup, on pull requests (as an artifact) and on `v*` tags (as a release asset).

```
uv run --with pytest --with pyserial pytest -q
uvx ruff check .
```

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
