# Modernization research (December 2026)

Source research for [ADR 0002](../adr/0002-modernization-path.md). Each claim carries its URL.
Facts about third-party products and Windows policy are as of 2026-12-16.

---

# Dongleless: installer, signing, driver, distribution, CI research (2026-12-16)

Read-only research. Repo files read: installer/dongleless.iss, installer/fetch-com0com.ps1,
.github/workflows/build.yml, README.md (Install/Risks), docs/adr/0001, dongleless/connect.py,
dongleless/ports.py, dongleless/dongle.py, ~/code/aokit/.github/workflows/release.yml.
(Written here because plan mode allowed only this file; intended target was the scratchpad.)

## 0. The one thing that matters most: com0com is on borrowed time

Facts:
- Microsoft's Windows Driver Policy removes default trust for kernel drivers signed under the
  deprecated cross-signed root program. Applies to Windows 11 24H2, 25H2, 26H1 and Server 2025
  from the April 2026 update; all future versions enforce it.
  https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818
- Evaluation mode first: kernel audits all driver loads; needs 250 h uptime (changed from 100 h in
  June 2026, 6B) and 3 restarts on Windows 11. If every driver passes, enforcement turns on; if any
  audited cross-signed driver would fail, the policy stays in evaluation and the period resets. (same URL)
  => Consequence: on a PC still in evaluation, com0com loads (and keeps that PC in evaluation).
     On a PC that already reached enforcement (clean machines, new PCs), com0com is blocked unless
     it is on Microsoft's allow list.
- Allow list: "a limited number of widely used, reputable cross-signed drivers"; contents are not
  published, no request process documented, and "there is currently no way to bypass the policy for
  an individual driver". https://support.microsoft.com/en-US/Windows/Hardware/Drivers/the-windows-driver-policy
- Detection: Code Integrity Operational log, event 3076 (audited, would block) / 3077 (blocked);
  policy state via `citool -lp -json`, eval policy {784c4414-79f4-4c32-a6a5-f0fb42a51d0d}.
  Correction: {8F9CB695-5D48-48D6-A329-7202B44607E3} is the cross-certificate *exceptions* allowlist, enforced on every
  Windows 11, and says nothing about whether com0com is blocked (checked on build 26300). Removing it (CiTool --remove-policy) is
  documented but weakens security; the README already correctly tells users not to. (same URL)
- Field reports 2025-2026: com0com Code 52 with Secure Boot on; projects (PortBridge, emupos) say the
  real fix is a Microsoft-signed virtual serial driver.
  https://github.com/dmajchrowski/PortBridge , https://emupos.readthedocs.io/en/latest/spikes/windows-serial/ ,
  https://github.com/matumi-software/koppel/issues/48
- No WHCP-signed open-source null-modem driver exists that I could find. com0com.com is a third-party
  site (403 to fetch) whose "3.0.0.0 signed" builds are still cross-signed/test-signed per search
  snippets; SourceForge 2.2.2.0 is what Dongleless uses. https://sourceforge.net/projects/com0com/
- Getting our own driver Microsoft-signed is not realistic for an individual:
  - Attestation signing is now "for testing purposes only"; retail = WHCP/HLK; both require Hardware
    Dev Center registration with an EV certificate (organizations).
    https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings
    https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation
- MSIX cannot install drivers at all. https://learn.microsoft.com/en-us/windows/msix/packaging-tool/know-your-installer
- Commercial signed alternatives (vendor claims only, licensing for redistribution unknown, would need a
  commercial agreement): HHD Virtual Serial Ports https://hhdsoftware.com/virtual-serial-ports ,
  Eltima VSPD (claims WHQL) https://www.virtual-serial-port.org/virtual-null-modem/ ,
  freevirtualserialports.com (HHD, free tier).

### Driverless option (biggest move, needs a spike)
Dongleless already drives Connect's UI through Chromium's `--remote-debugging-port` and patches
`hy.toy` in memory (dongleless/connect.py). The only reason for com0com is "Connect only unlocks when
a dongle answers" (docs/adr/0001). If the dongle I/O lives in a JS context reachable by CDP, the fake
dongle can be done in JS and the kernel driver disappears entirely:
1. In the CDP session evaluate `typeof require, typeof process, process.versions` → tells NW.js
   (Node in renderer) vs Electron with/without nodeIntegration.
2. Find where `hy.toy` talks to the serial port (serialport module / IPC channel). If it is in the
   renderer: monkeypatch the port list + port object so the fake-dongle replies (sniff.reply_for logic)
   come from JS. If it is in the Electron main process: `--inspect` reaches the main process only if
   the EnableNodeCliInspectArguments fuse is on (default on; check with
   `npx @electron/fuses read --app <path>`). https://www.electronjs.org/docs/latest/tutorial/fuses
3. Trade-offs: no driver, no admin rights, per-user install possible, no Secure Boot/driver-policy risk;
   but more coupling to Connect internals (already the case) and an extra debugging surface if --inspect
   is used (same 127.0.0.1 caveat as today).
This is the only path that makes the product robust on Windows 11 2026+. Do it before investing in
signing/winget.

## 1. Installer technology (Dec 2026)

- Inno Setup: latest stable 7.1.1 (2026-10-28); 6.7.4 still maintained; 7.2.0-preview-1 (Nov 2026).
  https://github.com/jrsoftware/issrc/releases , https://jrsoftware.org/files/is7-whatsnew.htm
  - 7.0: real 64-bit Setup (`SetupArchitecture=x64`), high-entropy ASLR by default, extended-length
    paths, ARM64EC compiler on Arm, larger LZMA2 dictionaries, new "stellar" wizard style.
    Breaking: Pascal types widen in 64-bit, `{sysnative}` not available, removed EnableFsRedirection,
    AppVerName/TimeStampsInUTC defaults changed, .isl can't #include.
  - 6.6: dark mode + custom styles for Setup/Uninstall, Segoe UI 9pt. https://jrsoftware.org/inno-setup/downloads
  - Signing: use the `[Setup] SignTool=` directive (signs Setup, Uninstaller and flagged files; required
    so the uninstaller is signed). 7.1.1 explicitly recommends switching to it.
    https://jrsoftware.org/ishelp/topic_setup_signtool.htm
  - Verdict: keep Inno Setup; move to 7.x 64-bit; it fits "admin install + run an external driver
    setup + custom Pascal logic" better than anything else here.
- WiX v7.0.1 (2026-10-26) / MSI: now enforces the Open Source Maintenance Fee EULA (`wix eula accept`),
  exempt under US$10k/yr revenue; driver install would still be a custom action. More ceremony, no gain.
  https://docs.firegiant.com/wix/osmf/ , https://github.com/wixtoolset/wix/releases
- NSIS: viable but no advantage over Inno (com0com itself is ANSI NSIS, the source of the ASCII-temp hack).
- MSIX: cannot install drivers (above). Only usable if the driverless spike succeeds; even then the
  CDP/Connect-restart behaviour would need full-trust desktop bridge.
- Velopack 1.2.161 (2026-09-29): per-user Setup.exe into %LocalAppData% with delta auto-updates;
  per-machine only via its MSI (`--msi --instLocation PerMachine`).
  https://docs.velopack.io/packaging/operating-systems/windows
  A driver would have to be installed by a separate elevated step → two installers. Good fit ONLY if
  the driverless spike works (then: per-user, no admin, auto-update, HKCU Run).

## 2. Code signing for an individual OSS maintainer

- SmartScreen facts (Microsoft Learn, updated 2026-08-17): EV no longer bypasses SmartScreen; OV/EV
  signed files still warn until reputation accrues, but reputation then carries across versions signed
  by the same identity; unsigned files restart at zero every release. Smart App Control on Win 11
  blocks unsigned files without reputation outright.
  https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
- Azure Artifact Signing (ex Trusted Signing): Basic US$9.99/month (5,000 signatures); public-trust
  certs for individuals ONLY in the USA and Canada; orgs in US, CA, EU, UK, AU, NZ, JP, KR, SG, CH, NO, IL.
  Needs paid Azure subscription; no EV. GitHub action: Azure/artifact-signing-action (v2.0.0).
  https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart ,
  https://learn.microsoft.com/en-us/azure/artifact-signing/faq
  → Likely unavailable to the maintainer as an individual outside US/CA.
- SignPath Foundation (free for OSS): OSI license, public release already made, CI-built from the
  repo, MFA, defined author/reviewer/approver roles, a "Code signing policy" section on the
  homepage/release page, cert issued to "SignPath Foundation" (not to you), discretionary approval.
  Only own code is signed (com0com's setup.exe keeps its own signature, which is fine).
  https://signpath.org/terms ; action: signpath/github-action-submit-signing-request (v2).
  Risks: repo must be public; adult-adjacent subject may matter at their discretion; "announce system
  changes and provide uninstallation" is already satisfied.
- Certum Open Source Code Signing: ~€69 net (token set) or cloud SimplySign variant; issued to the
  natural person as "Open Source Developer, <name>"; 1-year validity; cloud has 5,000 signatures/month.
  Cloud signing in CI is awkward (SimplySign desktop + TOTP).
  https://shop.certum.eu/open-source-code-signing.html , https://shop.certum.eu/open-source-code-signing-on-simplysign.html
- Recommendation: go public, apply to SignPath Foundation; fallback Certum OSS cloud.

## 3. Weight / runtime

- PyInstaller 6.22.3 is current. Onedir + pillow/psutil/pystray: typical 20-35 MB unpacked. Known AV
  false positives on unsigned PyInstaller builds; Nuitka standalone (folder) mode reported to trigger
  fewer, onefile modes of both trigger more. Evidence is anecdotal.
  https://discuss.python.org/t/pyinstaller-false-positive/43171 ,
  https://learn.microsoft.com/en-us/answers/questions/4078397/where-executables-created-by-pyinstaller-are-being
- Cheap wins: keep onedir (already), `--exclude-module` unused stdlib (tkinter, unittest, pydoc…),
  strip pillow to what pystray needs, keep UPX off (UPX increases AV hits), LZMA2/ultra64 in Inno.
- Rust rewrite (tray-icon + windows-rs + tungstenite for CDP + serialport crate): 2-5 MB, no
  interpreter, fewer AV heuristics. ~1k lines of Python today, so feasible, but it does NOT fix the
  driver/SmartScreen problems. Do it only after the driverless spike decides the architecture.

## 4. Distribution

- GitHub Releases: add SHA256SUMS + `actions/attest-build-provenance` (now `actions/attest`) as aokit
  does. Public repos use Sigstore public-good; private repos use GitHub's instance (plan-gated).
  https://docs.github.com/en/actions/concepts/security/artifact-attestations
- winget: Komac 2.17.2 (2026-11-03) supports Inno installers; WinGet Releaser action wraps it; needs a
  classic PAT (public_repo) on a fork. https://github.com/russellbanks/Komac ,
  https://github.com/vedantmgoyal9/winget-releaser . Policy check: content/metadata must be PEGI 12 and
  no sexually explicit content (2.1, 2.7) — metadata must stay neutral ("Lovense Connect without a
  dongle"); Lovense itself is not in winget-pkgs. Installer must support silent install (Inno
  /VERYSILENT /SUPPRESSMSGBOXES /NORESTART — already SuppressibleMsgBox-clean). The com0com
  "install device software?" Windows Security prompt can still appear in silent mode; winget validation
  may fail on it. https://learn.microsoft.com/en-us/windows/package-manager/package/windows-package-manager-policies
- Scoop: poor fit for an admin installer with a driver; skip.
- Auto-update: with Inno, a simple in-app "new version" check against GitHub Releases API + launch the
  new Setup silently is enough; Velopack only if driverless.
- Autostart: HKLM Run is fine for a per-machine install (runs unelevated per user, user can disable in
  Settings > Startup). Task Scheduler only needed for elevated or delayed start. If per-user
  (driverless), switch to HKCU Run.
- Uninstall: already removes ports, com0com (only if we installed it), Run value, state key. Add
  %PROGRAMDATA%\Dongleless (ports.json) cleanup via [UninstallDelete] if not already done.

## 5. CI hardening (from aokit/release.yml)

Current build.yml: tag-unpinned actions (checkout@v4, setup-uv@v6, upload-artifact@v4,
softprops/action-gh-release@v2), `contents: write` at job level on pull_request too,
`choco upgrade innosetup` unpinned, `${{ github.ref_name }}` interpolated directly into a pwsh
`run:` (template-injection pattern zizmor flags).
Apply:
1. Pin every action to a full SHA with `# vX.Y.Z` comment (aokit style); Dependabot/Renovate for
   github-actions to bump them.
2. Split into build (contents: read, runs on PR) and release (contents: write, id-token: write,
   attestations: write, only on tags) jobs; `persist-credentials: false` on checkout.
3. Pass github.ref_name/ref via `env:` not `${{ }}` inside scripts.
4. Pin Inno Setup: download the specific is-7_x_y release and verify SHA256 instead of choco latest.
5. step-security/harden-runner (audit egress): community tier supports GitHub-hosted Windows but only
   for PUBLIC repos. https://docs.stepsecurity.io/harden-runner
6. zizmor (v1.33.1, 2026-11-22) in CI for workflow linting. https://github.com/zizmorcore/zizmor
7. CodeQL for Python (+ actions language) and OpenSSF Scorecard action once public.
8. Signed annotated tags + tag-on-main + CI-green gates, SHA256SUMS, attestations, SBOM
   (anchore/sbom-action) — copy from aokit release.yml verbatim where possible.
9. Move to windows-2025 runner image; uv lockfile (`uv lock`) so PyInstaller deps are pinned by hash.

## Prioritized list

Quick wins (days, no money):
1. CI hardening items 1-4, 6, 9 above.
2. SHA256SUMS + build provenance attestation on releases.
3. Inno Setup 7.1.x 64-bit (SetupArchitecture=x64), WizardStyle modern dark-aware, `SignTool=` hook
   ready for when a cert exists.
4. PyInstaller excludes; measure installer size before/after.
5. Installer: detect enforced driver policy up front (citool state / event 3077) and say so before
   installing com0com, instead of after.

Bigger moves:
A. Spike the driverless fake dongle via CDP/--inspect (decides everything else).
B. Make repo public → SignPath Foundation signing (free) → Scorecard, harden-runner, CodeQL.
C. If A succeeds: per-user install, no admin, HKCU Run; consider Velopack for auto-update, then winget.
   If A fails: keep Inno + com0com, document affected Windows builds, evaluate a commercial
   WHQL-signed virtual serial driver license (HHD/Eltima).
D. Rust rewrite only after A, for size and AV-false-positive reasons.

---

# Dongleless: runtime / packaging research (2026-12-16)

Note: plan mode was active, so this file is written here instead of the requested
scratchpad path (/tmp/claude-1000/s/384760396473/scratchpad/research-runtime.md).

## What the app actually needs (from the repo)
- Tray icon + tooltip + Quit menu: `dongleless/app.py` (pystray + Pillow-drawn icon, `draw_icon`).
- Single-instance mutex via ctypes kernel32 (`claim_single_instance`), rotating log file.
- Fake dongle on a com0com port at 115200 (`dongleless/dongle.py`, pyserial); protocol lives in
  the top-level `sniff` module (`split_lines`, `reply_for`) — must be ported verbatim with its tests.
- Port-pair management (`dongleless/ports.py`, 403 lines): `setupc.exe` subprocess, winreg,
  SetupAPI via ctypes (problem code, device class move), state file.
- Connect process control (`dongleless/connect.py`): psutil find/kill/restart with
  `--remote-debugging-port`, hand-rolled HTTP `/json` + WebSocket CDP `Runtime.evaluate`.
- Build: PyInstaller `--onedir` + Pillow/psutil/pyserial/pystray, Inno Setup (en/es), CI on windows-2022.

Total ~1,000 LOC of Python; every external dependency maps 1:1 to a mature Rust crate or a
direct Win32 call.

## Options compared

| Option | Exe size (cited/estimated) | Runtime deps | AV/SmartScreen | Serial | Tray | Verdict |
|---|---|---|---|---|---|---|
| Rust (windows-sys + tray-icon/muda + serialport + tungstenite) | ~1–3 MB stripped (est.; cf. 1.7 MB stripped small server) | none (static CRT possible) | ML "Wacatac!ml" FPs reported on fresh Rust exes too; signing fixes most | serialport 4.x `COMPort` | tray-icon (Tauri) | **Best** |
| C# .NET 10 NativeAOT, raw Shell_NotifyIcon via P/Invoke | ~1.3–5 MB (hello world reports) | none | .NET 9 AOT zip flagged Wacatac too | System.IO.Ports | WinForms NotifyIcon NOT AOT/trim-ready (dotnet/winforms#4649 open) — must hand-roll | Viable 2nd |
| Go (fyne systray / gogpu systray, go.bug.st/serial) | ~5–10 MB (typical Go, est.) | none | Go FAQ itself admits frequent Windows FPs | go.bug.st/serial | fyne systray (cgo-free on Windows) | Works, no edge over Rust |
| Python slimmed (Nuitka standalone, no Pillow/psutil) | tens of MB onedir (est.) | bundled CPython | Nuitka standalone fewer FPs than PyInstaller (3 vs 11 VT anecdote); onefile same as PyInstaller | pyserial | pystray needs PIL → replace with ctypes Shell_NotifyIcon | Cheapest incremental |
| Bun `--compile` (aokit approach) | ~115 MB win-x64 in 1.4.4 (89–150 MB range); `--trim` experimental | bundled JSC | — | **node-serialport broken under Bun on Windows** (callbacks never fire, oven-sh/bun#23192, open) | none native | Reject |

### Evidence
- PyInstaller AV false positives are a known, documented class of problem (PyInstaller ships an
  antivirus issue template; "Wacatac.B!ml" reports):
  https://github.com/pyinstaller/pyinstaller/blob/develop/.github/ISSUE_TEMPLATE/antivirus.md ,
  https://www.pythonguis.com/faq/problems-with-antivirus-software-and-pyinstaller/ ,
  https://www.reddit.com/r/learnpython/comments/1d2pamz/pyinstaller_exe_falsely_flagged_as_wacatacb_virus/
- Nuitka: standalone (folder) fewer FPs; onefile stub looks like a dropper like PyInstaller:
  https://pydevtools.com/handbook/reference/nuitka/ , https://itch.io/post/10409802 ,
  https://libreddit.winscloud.net/r/Python/comments/1je94cf/pyside6_nuitka_is_very_impressive_some_numbers
  (anecdotal, size results conflict).
- Rust ML false positives exist too: https://users.rust-lang.org/t/why-my-windows-defender-think-my-rust-file-is-trojan/111832 ,
  https://users.rust-lang.org/t/trojan-win32-bearfoos-a-ml/137445 , wezterm#5074.
  .NET 9 AOT zip flagged: https://dylanbeattie.net/2024/12/09/dotnet-9-aot-zip-file-windows-defender-false-positives.html
- Go FAQ on FPs: https://golang.org/issue/21125 , https://forum.golangbridge.org/t/my-compiled-exe-file-is-declared-as-a-virus/34038
  => No language escapes ML heuristics; **code signing + Microsoft FP submission** is the real lever.
- Rust size settings (opt-level "z", lto fat, codegen-units 1, panic abort, strip):
  https://github.com/johnthagen/min-sized-rust , https://nnethercote.github.io/perf-book/build-configuration.html ,
  https://doc.rust-lang.org/cargo/reference/profiles.html ; stripped small binary 1.7 MB example:
  https://lifthrasiir.github.io/rustlog ; 18→7 MB case: https://shane-o.dev/articles/rust-binary-size
- tray-icon (tauri-apps, Windows supported, needs Win32 event loop on the thread, menus via muda):
  https://github.com/tauri-apps/tray-icon , https://crates.io/crates/tray-icon
- serialport-rs (Windows `COMPort`, uses windows-sys; "looking for maintainers, especially Windows"):
  https://docs.rs/crate/serialport/latest , https://docs.rs/crate/serialport/latest/source/src/windows/com.rs
- cargo-xwin cross-compile to x86_64-pc-windows-msvc from Linux, `cargo xwin test` under wine,
  `+crt-static` via rustflags: https://github.com/rust-cross/cargo-xwin , https://jake-shadle.github.io/xwin/
- Bun sizes and `--trim`: https://github.com/oven-sh/bun/issues/14546 (1.4.4 windows-x64 115.3 MB;
  hello world 121 MB default / 68 MB --trim / 24 MB AOT --trim, canary, experimental),
  https://bun.com/docs/compiler/executables
- Bun + serialport on Windows: https://github.com/oven-sh/bun/issues/23192 , #19727, #10704
  (reproduced with com0com specifically).
- WinForms trimming/NativeAOT epic still open: https://github.com/dotnet/winforms/issues/4649 ;
  NativeAOT docs: https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/ ;
  size anecdotes: https://github.com/dotnet/runtime/issues/79003 (4.8 MB .NET 7), https://www.github.com/ascpixi/smolsharp
- Go tray: https://pkg.go.dev/fyne.io/systray , pure-Go gogpu/systray v0.1.0 (May 2026):
  https://dev.to/kolkov/we-built-a-pure-go-system-tray-library-because-every-alternative-requires-cgo-gogpu-may-2026-3h2i
- Signing: Azure Artifact Signing (ex-Trusted Signing) Basic $9.99/month, 5,000 signatures,
  gives SmartScreen base reputation: https://azure.microsoft.com/en-us/pricing/details/artifact-signing/ ;
  free OSS signing via SignPath mentioned in https://dev.to/tana_shahh/my-open-source-security-scanner-got-flagged-as-a-trojan-by-windows-defender-558n

Unverified / estimates (measure before quoting): current Dongleless onedir and installer size
(likely tens of MB — check the CI artifact), Rust final exe for this app (estimate 1–3 MB with
tray-icon + serialport + tungstenite), Go size.

## Recommendation (ranked)
1. **Rewrite in Rust** (single static exe, ~100x smaller than today's bundle, no interpreter, no
   bootloader-unpacking pattern AV hates, fast start, few MB RAM).
   - Crates: `tray-icon` + `muda` (tray/menu; embed .ico via `include_bytes!`, no Pillow),
     `windows-sys` features `Win32_Devices_DeviceAndDriverInstallation` (SetupAPI),
     `Win32_System_Registry`, `Win32_System_Diagnostics_ToolHelp`/`Threading` (replace psutil),
     `Win32_System_Threading` CreateMutexW (single instance); `serialport` 4.x;
     `tungstenite` (sync) for CDP — skip chromiumoxide (tokio, heavy, only `Runtime.evaluate` needed);
     `serde_json`; `log` + small rotating file logger; `embed-resource`/`winresource` for icon+manifest.
   - Profile: opt-level="z", lto=true, codegen-units=1, panic="abort", strip=true;
     `-C target-feature=+crt-static` so no VC++ redistributable.
   - Architecture: pure-logic crate (sniff protocol, controller state machine, CDP frame/reply
     parsing, port-pair selection) behind traits — tests run natively on Linux (`cargo test`) just like
     today's fakes; thin `#[cfg(windows)]` adapter module. CI: Linux job for tests + `cargo xwin build`
     (or `cargo xwin test` under wine); windows-latest job for the smoke run (`setup` exit 2) and Inno Setup.
   - Keep Inno Setup (multilingual en/es already, mature, ISCC on windows runner). Keep com0com fetch.
   - Port aokit's supply-chain hardening: pinned-SHA actions, harden-runner, SHA256SUMS,
     `actions/attest-build-provenance`, SBOM (cargo-cyclonedx), signed tags.
   - Sign exe + installer (Azure Artifact Signing or SignPath OSS) — biggest single AV/SmartScreen win.
   - Effort: ~4–7 focused days (ports.py SetupAPI/registry is the bulk; connect.py CDP ~1 day;
     tray/app ~1 day; CI/installer ~1 day) + real-Windows validation with Lovense Connect.
2. **.NET 10 NativeAOT** with hand-rolled Shell_NotifyIcon (CsWin32) — similar size, nicer Win32
   ergonomics, but WinForms NotifyIcon is not AOT-safe and cross-building from Linux is not supported
   for NativeAOT Windows targets (needs windows runner).
3. **Slim Python** as a stop-gap: replace pystray+Pillow with ctypes Shell_NotifyIcon + shipped .ico,
   psutil with ctypes Toolhelp32, move to Nuitka `--standalone` (not onefile). Lowest risk, still tens of MB.
4. Go: fine technically, but no advantage over Rust and well-known Windows FP history.
5. Bun/aokit-style: reject — 90–150 MB, serialport broken on Windows under Bun.

## Must-port checklist
- `sniff.split_lines`, `sniff.reply_for` (incl. DeviceType version 99 / firmware probe behaviour), MAX_PENDING_BYTES tail rule.
- dongle serve loop: reopen on failure, 0.2 s timeouts, drop-on-write-timeout logging.
- ports.py: free-pair search, setupc invocation + exit codes, driver-blocked detection (problem code),
  device class move to Ports, state file under registry/LocalAppData, installer exit codes 2/3.
- connect.py: Connect exe discovery, own-process filter, debugging port arg parsing, restart-once,
  `/json` page listing, WebSocket handshake/masking/frame read, Runtime.evaluate reply matching by id,
  state machine timings.
- app.py: states/tooltips (texts.py en/es), single-instance, log location, CLI `setup` subcommands.

---

# Dongleless i18n research (2026-12-16)

Read-only research. Nothing in the repo was edited. (Plan mode was active, so this file is
written here instead of the scratchpad path that was requested.)

## 0. Current state (repo)
- `dongleless/texts.py`: two hard-coded dicts (`ENGLISH_TEXTS`, `SPANISH_TEXTS`), 7 keys, picked by
  `language_id & 0x3FF == 0x0A` (primary LANGID from `GetUserDefaultUILanguage`). Anything not Spanish -> English.
- `dongleless/app.py:183` passes `texts.for_language(language_id)` to the tray.
- `installer/dongleless.iss`: `[Languages]` en (`compiler:Default.isl`), es (`compiler:Languages\Spanish.isl`);
  5 `[CustomMessages]` per language, written by hand, separate from texts.py (two sources of truth).
- Tooltip limit: NOTIFYICONDATAW.szTip is 128 WCHARs incl. the null -> 127 UTF-16 code units
  (https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ns-shellapi-notifyicondataw). Counting
  must be UTF-16 code units, not Python `len()` (emoji / astral chars count as 2).

## 1. Message format

| Format | Status 2026 | Fit for ~10 strings, no plurals yet |
|---|---|---|
| Fluent (.ftl) | Spec 1.0; fluent-rs active (last commit 2026-09-27, https://github.com/projectfluent/fluent-rs); fluent-bundle 0.16.0 (2025-05, https://crates.io/crates/fluent-bundle) | Best. Monolingual, readable `key = value`, plurals/selectors later for free, first-class in Rust tooling and Weblate. |
| gettext (.po/.mo) | Mature; Python stdlib `gettext`; Babel 2.19.0 (2026-11-24, https://pypi.org/project/Babel/) | OK, but source-string-as-key and .mo compile step; i18n-embed docs call it "technically inferior to fluent" (https://docs.rs/i18n-embed). |
| Unicode MessageFormat 2 | Stable since CLDR 47 / ICU 77, March 2025 (https://blog.unicode.org/2025/03/unicode-cldr-47-release-messageformat-2.html, https://cldr.unicode.org/downloads/cldr-47). ICU4X has only an experimental parser in `icu_experimental` (https://github.com/unicode-org/icu4x/blob/main/components/experimental/src/messageformat/mod.rs). Third-party: Rust `mf2` 3.0.0 (https://crates.io/crates/mf2), Python `messageformat2` 1.1.0 (https://pypi.org/project/messageformat2/). | Future standard, but tooling and Rust implementation are young. Not worth it today. Fluent maps cleanly to MF2 later if ever needed. |

### Python libraries
- `fluent.runtime` 0.4.0 — last release 2023 (https://pypi.org/project/fluent.runtime/), repo still touched 2026-06
  (https://github.com/projectfluent/python-fluent). Depends on `babel`, `pytz`, `attrs`, `fluent.syntax`,
  `typing-extensions` (PyPI metadata). Babel wheel alone is ~11 MB (babel-2.19.0-py3-none-any.whl, 10,983,582 bytes)
  -> bad for the "reduce weight" goal in a PyInstaller build.
- `fluent.syntax` 0.19.0 — parser only, light (only typing-extensions). Enough for simple messages without plurals.
- stdlib `gettext` — zero deps, needs .mo compilation at build time.
- `locale.getdefaultlocale()` is env-var/POSIX-oriented and does not give the Windows UI language
  (https://docs.python.org/3/library/locale.html) -> use ctypes on Win32 API.

### Rust crates
| Crate | Version / date | Notes |
|---|---|---|
| `i18n-embed` + `i18n-embed-fl` | 0.16.0 (2025-07) / 0.10.1 (2026-07-23); repo active 2026-11 (https://github.com/kellpossible/cargo-i18n) | Fluent loader, embeds .ftl via `rust-embed`, `fl!()` checks message id AND argument names at compile time against the fallback language (https://docs.rs/i18n-embed-fl/latest/i18n_embed_fl/macro.fl.html). Feature `desktop-requester`/`system-requester` uses `sys-locale`. ~6M recent downloads. **Recommended.** |
| `fluent-bundle` / `fluent` | 0.16.0 / 0.17.0 (2025-05) | Low-level; use directly if you want zero macro magic. `fluent-pseudo` 0.3.3 for pseudo-localization. |
| `fluent-templates` | 0.15.1 (2026-08) | Alternative static loader, compile-time embedding, no compile-time key check. |
| `rust-i18n` | 4.2.4 (2026-09-29, https://crates.io/crates/rust-i18n) | YAML/JSON/TOML + `t!` macro, embedded at compile time; keys are runtime strings; not Fluent, weaker translator tooling. |
| `es-fluent` | 0.23.0 (2026-12-12), only ~21k total downloads (https://crates.io/crates/es-fluent) | Type-safe derives over Fluent; too young to bet on. |
| `sys-locale` | 0.3.2 (https://crates.io/crates/sys-locale) | On Windows calls `GetUserPreferredUILanguages(MUI_LANGUAGE_NAME)` (source: https://github.com/1Password/sys-locale/blob/main/src/windows.rs). |

## 2. Locale detection on Windows
- `GetUserDefaultUILanguage` returns only a LANGID; MS says "An application can retrieve the language name using
  GetUserPreferredUILanguages" (https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getuserdefaultuilanguage).
  LIP/supplemental UI languages come back as `LOCALE_CUSTOM_UI_DEFAULT` (same page) -> current code would misdetect them.
- `GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, ...)` returns the ordered BCP-47 list (e.g. `es-MX`, `en-US`)
  (https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getuserpreferreduilanguages).
- `GetUserDefaultLocaleName` is the *regional format* locale, not the display language — don't use it for UI text
  (MS distinguishes UI language vs locale: https://learn.microsoft.com/en-us/windows/win32/intl/user-interface-language-management).
- MS's own fallback model: each preferred language then its neutral form (fr-FR, fr, ...), then a guaranteed-good
  fallback (same page). Implement: for each preferred tag -> exact match -> language+script -> bare language; then `en`.
- Regional variants: ship `es` (neutral, Latin-American-friendly), `pt-BR` and `pt-PT` separately if both exist
  (they differ a lot), `zh-Hans` vs `zh-Hant` (map zh-TW/zh-HK/zh-MO -> Hant; Inno already special-cases this,
  see section 3). Let users override with a setting/env var.

## 3. Installer i18n (Inno Setup)
- Latest: Inno Setup 7.2.0 (2026-11-23, https://github.com/jrsoftware/issrc/releases).
- Official .isl files shipped with Inno (https://github.com/jrsoftware/issrc/tree/main/Files/Languages):
  Arabic, Armenian, BrazilianPortuguese, Bulgarian, Catalan, ChineseSimplified, ChineseTraditional, Corsican, Czech,
  Danish, Dutch, Finnish, French, German, Hebrew, Hungarian, Icelandic, Italian, Japanese, Korean, Lithuanian,
  Norwegian, Polish, Portuguese, Russian, Slovak, Slovenian, Spanish, Swedish, Tamil, Thai, Turkish, Ukrainian, Uzbek.
  Official = "actively maintained and of high quality"; unofficial = unknown quality, may be stale (Romanian is
  unofficial and only 6.1.0+) (https://jrsoftware.org/files/istrans/).
- Detection: `LanguageDetectionMethod=uilanguage` (default) uses `GetUserDefaultUILanguage`
  (https://jrsoftware.org/inno-setup/documentation/topic_setup_languagedetectionmethod.htm). Match order: primary+sub
  language, then primary only, zh-Hans/zh-Hant excluded from cross-match, then first listed language
  (https://jrsoftware.org/inno-setup/documentation/topic_languagessection.htm).
- `ShowLanguageDialog=auto` shows the picker only when no match is found
  (https://jrsoftware.org/inno-setup/documentation/topic_setup_showlanguagedialog.htm). Recommended. Default `yes`
  always asks. `UsePreviousLanguage` keeps upgrades consistent.
- `EmitLanguagesSection` ISPP function generates a `[Languages]` section for all official languages
  (Inno whatsnew, https://jrsoftware.org/files/is7-whatsnew.htm).
- `MessagesFile` accepts several files, later ones override: `"compiler:Languages\Spanish.isl,build\l10n\es.isl"`
  (languages section doc). .isl files cannot contain `#` directives (whatsnew) -> generate plain .isl.
- Built-in translated custom messages exist, e.g. `LaunchProgram=Launch %1` — can replace the hand-written
  `StartAfterInstall` (https://jrsoftware.org/inno-setup/documentation/topic_custommessagessection.htm).
- **Single source of truth**: keep `locales/<lang>/installer.ftl` next to `locales/<lang>/tray.ftl`; a build step
  (Python script, already have installer tooling) converts installer.ftl -> `build/l10n/<lang>.isl`
  (`[CustomMessages]`, `%1`/`%n` placeholders) and emits `[Languages]` entries only for languages that have both an
  official Inno .isl and a complete installer.ftl. Fluent `{ $code }` -> Inno `%1` via a fixed arg order.

## 4. Translation workflow (OSS)
- **Hosted Weblate**: Libre plan gratis for public libre projects, "same limits as the 160k plan"
  (https://weblate.org/en/hosting/). Supports Fluent `.ftl` as monolingual format, mask `locales/*/messages.ftl`
  (https://docs.weblate.org/en/latest/formats/fluent.html). `max-length:127` check flag
  (https://docs.weblate.org/en/latest/user/checks.html#check-max-length). Commits back via Git/PR. Open-source
  platform, can self-host.
- **Crowdin**: free for open-source after an application (https://crowdin.com/product/for-open-source); per Tolgee's
  comparison it requires contributing to its global TM (https://tolgee.io/tolgee-vs-crowdin — competitor source).
- **Tolgee**: Apache-2.0 core, "Open-source projects get a free Cloud plan" (https://tolgee.io/pricing/self-hosted).
- Transifex: no current OSS free tier verified — not recommended.
- Caveat (not verified): check each platform's content policy for an adult-toy-adjacent project before applying.
- Practical recommendation: with ~15 strings, start with GitHub PRs + CI checks; move to Hosted Weblate Libre once
  outside translators appear (Fluent + max-length + Git integration fit best).
- **CI checks (pytest, no platform needed)**:
  1. every locale parses (fluent.syntax / Rust: fluent-syntax);
  2. key parity vs `en` (no missing, no extra);
  3. placeholders match `en`;
  4. tray strings <= 127 UTF-16 code units: `len(s.encode("utf-16-le")) // 2 <= 127`;
  5. installer languages are a subset of official Inno .isl;
  6. pseudo-locale (`qps-ploc` style, +30-40% length, accented) generated in tests to catch overflow and
     hard-coded strings (https://learn.microsoft.com/en-us/globalization/methodology/pseudolocalization;
     Rust: `fluent-pseudo`).
- **README**: GitHub picks one README by location only, no per-language selection
  (https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-readmes).
  Convention: `README.md` (English, canonical) + `README.es.md` etc., with a language switcher line at the top of
  each, and a note that translations may lag. Translate only README, not GLOSSARY/docs.

## 5. Language priorities
- Lovense Connect (the app Dongleless serves), App Store metadata: EN, FR, JA, RO, RU, ES
  (iTunes lookup id 1273067916, v3.4.9, https://apps.apple.com/us/app/lovense-connect/id1273067916).
- Lovense Remote: EN, FR, DE, JA, KO, PL, PT, RU, ES, ZH (iTunes lookup id 1027312824).
- Lovense web guides for cam models: EN, FR, ES, IT, RU, DE, JA
  (https://www.lovense.com/cam-model/guides/Lovense-Connect-App/Basic-Guides).
- Windows display-language share: Microsoft publishes none. Best public proxy = Steam survey Nov 2026
  (https://store.steampowered.com/hwsurvey/): English 39.50%, Simplified Chinese 21.90%, Russian 10.22%,
  Spanish-Spain 4.68%, Portuguese-Brazil 4.34%, German 2.89%, French 2.44%, Japanese 2.27%, Polish 1.78%,
  Korean 1.30%, Turkish 1.28%, Traditional Chinese 1.27%. (Gaming audience, not Lovense audience.)
- Suggested tiers (all tier-1 have official Inno .isl):
  - Tier 1: en, es, pt-BR, ru, fr, de, ja
  - Tier 2: it, pl, ko, zh-Hans, ro (ro: Connect supports it — cam-studio market — but Inno .isl is unofficial/stale;
    installer could fall back to English for ro while the tray is translated)

## 6. Recommendation
### Python now
- Move strings to `locales/<lang>/tray.ftl` + `installer.ftl` (simple `key = value`, no selectors yet).
- Load with `fluent.syntax` (light) or a tiny stdlib reader for the simple subset; avoid `fluent.runtime`
  (pulls Babel ~11 MB + pytz). Ship .ftl as PyInstaller data files.
- Detect with ctypes `GetUserPreferredUILanguages(MUI_LANGUAGE_NAME)`, negotiate exact -> language -> `en`,
  per-key fallback to English when a translation is missing.
- Generate Inno `[CustomMessages]` .isl + `[Languages]` from the same .ftl at build; `ShowLanguageDialog=auto`,
  `UsePreviousLanguage=yes`.
- Add the pytest checks from section 4.
### Rust later
- Same `locales/` tree, unchanged. `i18n-embed` (features `fluent-system`, `desktop-requester`) + `i18n-embed-fl`
  (`fl!` compile-time id/arg checks) + `rust-embed`; detection via `sys-locale` (already uses
  GetUserPreferredUILanguages). Strings are embedded in the single .exe. Optional `fluent-pseudo` for tests.
- Skip MF2 for now; revisit when ICU4X ships a stable MessageFormat component.
