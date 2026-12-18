### Requirement: Release workflows are hardened
Source: #62 S5
Workflows SHALL use SHA-pinned actions, least privilege, a tag-only release job and a pinned, hash-checked Inno Setup.

#### Scenario: Workflow audit
- WHEN zizmor runs
- THEN it reports no findings

### Requirement: Releases are verifiable
Source: #62 S5
CI SHALL test a silent install, run and uninstall; a `v*` tag SHALL sign and publish the setup, its `.minisig`, SHA256SUMS, an SBOM and a provenance attestation, and SHALL fail without the signing secret.

#### Scenario: Tagged release
- WHEN a tag is pushed
- THEN `gh attestation verify` passes on the setup

### Requirement: The program is one Rust binary
Source: #35 S1
The program SHALL be a single `Dongleless.exe` built with Cargo, with the `dongleless` (tray) and `dongleless inspect-connect` commands, and the repository SHALL hold no Python.

#### Scenario: Repository search
- WHEN the repository is searched
- THEN there is no `*.py` file or `pyproject.toml`, and `cargo test` passes on Linux

### Requirement: Connect control states and restart
Source: #35 S2
Connect control SHALL report `ready`, `waiting`, `not_installed` or `error`, use fixed CDP expressions, allow 60 seconds for startup and restart Connect at most once with a debugging port.

#### Scenario: Unlock answers false
- WHEN the debugger answers the unlock with `false`
- THEN the state is `waiting`, and after 60 seconds it is `error`

### Requirement: Native notification-area tray
Source: #35 S3
The tray SHALL be a Windows notification-area icon with the state as tooltip and a menu with the state line and Quit.

#### Scenario: Unsupported language
- WHEN the Windows UI language has no locale
- THEN the tooltip uses the text of `locales/en/tray.ftl`

### Requirement: Size and safety gates
Source: #84 S15
The release `.exe` SHALL be at most 6 MiB, CI SHALL run tests, clippy, fmt and cargo-deny, and `unsafe` SHALL exist only in the `win32` module.

#### Scenario: Oversized build
- WHEN the built `.exe` exceeds 6 MiB
- THEN the CI size gate fails

### Requirement: Updates only on request
Source: #84 S10
The tray SHALL check GitHub Releases about 90 seconds after start and every 6 hours, retrying sooner after a failure, and SHALL download nothing until the user chooses the update; it SHALL then verify the setup's minisign signature before running it with a visible progress window.

#### Scenario: Newer release
- WHEN a newer release exists
- THEN the menu offers the update and no download starts until it is chosen

### Requirement: Per-user setup wizard
Source: #62 S1, #101 S1, #101 S2
The release SHALL ship an Inno Setup wizard `Dongleless-Setup-<version>.exe` that always shows the list of the 12 tray languages, preselecting the Windows match or, on an upgrade, the previous pick, installing per user without administrator rights into `%LOCALAPPDATA%\Programs\Dongleless` (changeable), with checked desktop-shortcut and start-with-Windows tasks, a Start menu entry and a final page that opens Dongleless. An interactive setup SHALL save the picked language as the Language choice, the REG_SZ value `Language` under `HKCU\Software\Dongleless` holding its Inno name (`pt_BR`); a silent setup SHALL never write it.

#### Scenario: Standard user setup
- WHEN a standard user runs the setup
- THEN no UAC prompt appears and every wizard page is in the chosen language

#### Scenario: Silent update
- WHEN the Updater runs the setup silently
- THEN the Language choice is unchanged

### Requirement: Welcome window after installing
Source: #62 S2
After an interactive install the program SHALL open a translated welcome window saying it runs next to the clock and to open Lovense Connect.

#### Scenario: First run only
- WHEN the setup finishes with the open option checked
- THEN the welcome window appears once, and not after an update or at sign-in

### Requirement: Signature binds the version
Source: #62 S4
A downloaded setup SHALL run only if its minisign signature was made for the version the release offers.

#### Scenario: Older setup under a newer tag
- WHEN an older signed setup is published under a newer tag
- THEN it does not run

### Requirement: Uninstall and migration
Source: #62 S6, #101 S3
Uninstalling SHALL remove the program, shortcuts, sign-in entry and the `Language` value (and `HKCU\Software\Dongleless` when empty), close a Connect left with a debugging port and keep `%LOCALAPPDATA%\Dongleless`; installing over 0.4 or earlier SHALL run its uninstaller first and stop if the user refuses.

#### Scenario: Old per-machine install
- WHEN an old per-machine install exists
- THEN the setup never leaves two copies

### Requirement: Installation is documented
Source: #62 S7, #105 S7
Both user guides SHALL describe the wizard, updates and uninstall, and both the READMEs and the user guides SHALL describe the SmartScreen warning.

#### Scenario: Guide check
- WHEN a test reads both user guides
- THEN neither mentions Velopack and both name the new setup

### Requirement: Winget submission of tagged releases
Source: #45 S1
`winget/` SHALL hold a neutral multi-file manifest template for `Aeternus.Dongleless`, and a `v*` tag SHALL submit the release to winget with a pinned, hash-checked Komac only when `WINGET_TOKEN` exists; `docs/winget.md` SHALL describe the manual first submission.

#### Scenario: No token
- WHEN a tag is pushed without `WINGET_TOKEN`
- THEN the winget job logs a skip and succeeds

### Requirement: Static C runtime and embedded resources
Source: #84 S1
The release exe SHALL import no VC runtime DLL and SHALL embed the Dongleless icon, an application manifest and version info matching Cargo.toml; the size gate SHALL fail a build that imports one.

#### Scenario: Runtime imported
- WHEN the gate is given an exe importing VCRUNTIME140.dll
- THEN it fails

### Requirement: Own approved icon
Source: #84 S32
The program, setup, shortcuts, Installed apps entry and tray SHALL use the approved Dongleless mark, without Lovense's logo, wordmark or name.

#### Scenario: Installed
- WHEN the setup is installed
- THEN the shortcut and Installed apps show the approved icon

### Requirement: Robust tray icon
Source: #84 S4
The tray SHALL retry a failed add, re-add after a failed modify, use a stable GUID and notify-icon version 4, draw at the DPI's small-icon size with a glyph per state, and open the menu on left click.

#### Scenario: First add fails
- WHEN the first add fails and a retry succeeds
- THEN the icon shows the current state

### Requirement: Hidden icon and second launch notices
Source: #84 S5 S11
The welcome window SHALL say the icon may be under ^ on Windows 11; a second launch SHALL make the running icon show a notification and exit 0.

#### Scenario: Second launch
- WHEN Dongleless is opened while it runs
- THEN the existing icon notifies and no second icon appears

### Requirement: Diagnostic log
Source: #84 S6
The log SHALL record version, language, Windows build, state changes, Connect restarts and the last CDP error, keep early messages and survive a failed rotation.

#### Scenario: Error state
- WHEN the state turns to Error
- THEN the log holds the change and the last CDP error

### Requirement: Low idle cost
Source: #84 S7
Once Ready, Connect SHALL be checked every 5 seconds through a held process handle with EcoQoS on, and Quit SHALL be noticed within about a second.

#### Scenario: Ready for a minute
- WHEN Connect stays Ready for a minute
- THEN about 12 checks are made

### Requirement: Clean Connect close and resilient unlock
Source: #84 S8 S9
Connect SHALL be closed through the debugging port, then by force after 3 seconds; a failing window SHALL NOT stop the others, and each window SHALL keep one websocket.

#### Scenario: One window fails
- WHEN one window errors on every tick and the toy window works
- THEN the state becomes Ready

### Requirement: Console output
Source: #84 S12
version and help SHALL print to the console they were started from.

#### Scenario: Version in PowerShell
- WHEN Dongleless.exe --version runs in PowerShell
- THEN the version is printed there

### Requirement: Pinned toolchain and clean tree
Source: #84 S13 S14
The workspace SHALL pin its toolchain, use edition 2024 and workspace lints, and hold no dead tooling or unignored caches.

#### Scenario: Windows clippy
- WHEN clippy runs for x86_64-pc-windows-msvc with warnings denied
- THEN it passes

### Requirement: Fast strict CI with one required check
Source: #84 S15 S25
CI SHALL cache builds, pin tools and actions, run cargo-deny and a Linux test job, cancel outdated PR runs, and aggregate every job into CI passed, the only check the main ruleset requires.

#### Scenario: Job renamed
- WHEN a ruleset requires a job no workflow defines
- THEN the xtask test fails

### Requirement: Extra repository checks
Source: #84 S26 S27
Pull requests SHALL run title, workflow, link, dependency and code scanning checks, and Renovate SHALL manage dependencies and pinned tools.

#### Scenario: Broken anchor
- WHEN a README anchor is renamed and a link to it is not
- THEN the docs check fails

### Requirement: Setup handles upgrades and unsupported PCs
Source: #84 S16 S17
The setup SHALL keep the existing folder, refuse unsupported Windows with a clear message and wait for the tray on uninstall; CI SHALL test the upgrade and a non-ASCII folder.

#### Scenario: Upgrade
- WHEN a newer setup runs over an install
- THEN no folder page is shown

### Requirement: Release gates and isolated signing
Source: #84 S18 S19 S24
A release SHALL require a signed annotated tag on main with green CI and a changelog section; the minisign key SHALL be used only in a job in the release environment; Authenticode signing SHALL run only when configured.

#### Scenario: Lightweight tag
- WHEN a lightweight tag is pushed
- THEN the release stops before signing and names the gate

### Requirement: Release notes and verified downloads
Source: #84 S20 S28
Release notes SHALL come from CHANGELOG.md; each release SHALL also upload Dongleless-Setup.exe and a job SHALL verify the public assets.

#### Scenario: Published release
- WHEN the release is published
- THEN the smoke job verifies the setup and the latest pointer
