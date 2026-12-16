# dongleless

Lovense Virtual Bluetooth: virtual serial dongle for Lovense Connect using the PC's built-in Bluetooth

## Detection probe

`sniff.py` answers one question: does Lovense Connect talk to a virtual serial port as if it were the Lovense USB dongle? It stands in for the dongle, records everything Connect sends and replies only enough to keep it talking. It does not reach any toy.

Connect writes to `COM10`, com0com carries the bytes to `COM11`, and the probe reads them there.

## Run the test on Windows 11

Unplug the real Lovense dongle first.

### 1. Read this before installing com0com

com0com is a kernel driver. Its project publishes no build signed through Microsoft's current Hardware Dev Center program. Its "signed" builds are cross-signed with a publisher's own certificate:

| Build | Certificate issued | With Secure Boot on |
| --- | --- | --- |
| 2.2.2.0 x64 signed | 2010 | Meets Microsoft's exception for certificates issued before 29 July 2015 |
| 3.0.0.0 signed | 2016 | Does not meet that exception, expect Windows to block it |

Use **2.2.2.0 x64 signed**.

Windows 11 24H2 and later may still block it. Starting with the April 2026 update, Windows stops trusting cross-signed drivers that are not on Microsoft's allow list. The policy first runs in an evaluation mode that only audits, then enforces on PCs that loaded no such driver during the evaluation. Whether com0com is on the allow list is not documented.

These conclusions come from the signatures inside the packages and from Microsoft's documentation. They have not been tried on a Windows 11 machine.

If Windows blocks the driver (Device Manager shows a warning on the com0com devices), stop there and report it. Do not turn off Secure Boot or enable test signing without accepting that it weakens the security of the whole PC.

Sources:

- [Kernel-mode code signing policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-)
- [Removing trust for the cross-signed driver program](https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818)
- [com0com downloads](https://sourceforge.net/projects/com0com/files/com0com/)

### 2. Install com0com

1. Download [com0com-2.2.2.0-x64-fre-signed.zip](https://sourceforge.net/projects/com0com/files/com0com/2.2.2.0/com0com-2.2.2.0-x64-fre-signed.zip/download) and extract it.
2. Run `setup.exe` as administrator and follow the wizard.
3. If Windows asks whether to trust software from "Steven William Hatchett", that is the publisher who signed this build.

### 3. Create the `COM10` and `COM11` pair

1. Open **Setup Command Prompt** from the com0com folder in the Start menu, as administrator.
2. Create the pair:

   ```
   install PortName=COM10 PortName=COM11
   ```

3. Check it:

   ```
   list
   ```

   The output must show one port named `COM10` and its partner named `COM11`. Device Manager must show them without warnings.

If `COM10` or `COM11` is already used by another device, pick two free numbers and pass the second one to the probe with `--port`.

### 4. Run the probe

1. Install [uv](https://docs.astral.sh/uv/) in a PowerShell window, then open a new window:

   ```
   winget install --id=astral-sh.uv -e
   ```

2. Download this repository and go to its folder.
3. Start the probe:

   ```
   uv run sniff.py
   ```

   It prints `Listening on COM11 at 115200 8N1` and waits. uv fetches Python and `pyserial` on the first run.

Options:

| Option | Effect |
| --- | --- |
| `--port COM21` | Listen on another port instead of `COM11` |
| `--log PATH` | Write the log somewhere else. The default is `sniff.log` in the current folder, appended to on each run |
| `--listen-only` | Record without ever replying |

If the port is missing or busy, the probe lists the available ports and exits.

### 5. Open Lovense Connect

With the probe running, close Lovense Connect completely and open it again. Wait about a minute. If Connect offers to search for toys, start a search. Every received chunk and every reply appears in the console with a timestamp.

### 6. Read the verdict

Press **Ctrl+C** in the probe window. It prints the number of bytes received, the `func` values seen, the verdict and the log file path.

| Verdict | Meaning |
| --- | --- |
| `nothing received` | Connect never wrote to the port. Check the pair with `list`, that the probe is on the other end of it, and restart Connect |
| `data received, but no DeviceType; request` | Something wrote to the port but never asked for the dongle. Keep the log |
| `Connect asked for the dongle` | Connect sent `DeviceType;` but no JSON request followed the reply. Expected with `--listen-only` |
| `Connect accepted the dongle` | Connect sent a JSON request after the `D:` reply, so it treats the probe as a dongle |

## Protocol notes

Observed in Lovense Connect 1.9.11, read for interoperability, and in the dongle support of [Buttplug](https://github.com/buttplugio/buttplug) (BSD-3).

- Connect tries every serial port, with no VID/PID filter, at 115200 8N1 and writes `DeviceType;\r\n`.
- It accepts as a dongle a reply starting with `D:` (current dongle) or `A:`, `B:`, `C:` (old one).
- It may send `{"type":"usb","func":"DFU"}` to update firmware. The version is the second field of the `DeviceType;` reply.
- JSON messages are newline separated: `usb` (`init`, `search`, `stopSearch`) and `toy` (`search`, `stopSearch`, `statuss`, `command`).

The probe replies with `\r\n`-terminated lines:

| Received | Reply |
| --- | --- |
| `DeviceType;` | `D:99:AABBCCDDEEFF;` (high version, so no update is offered) |
| JSON `init` | same `type` and `func`, `"result":100` |
| JSON `search` | same `type` and `func`, `"result":205` |
| JSON `stopSearch` | same `type` and `func`, `"result":206` |
| `DFU` and anything else | none |

## Development

```
uv run --with pytest --with pyserial pytest -q
uvx ruff check .
```
