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
Source: #35 S5
The release `.exe` SHALL be at most 6 MiB, CI SHALL run tests, clippy, fmt and audit, and `unsafe` SHALL exist only in the `win32` module.

#### Scenario: Oversized build
- WHEN the built `.exe` exceeds 6 MiB
- THEN the CI size gate fails

### Requirement: Updates only on request
Source: #62 S3
The tray SHALL check GitHub Releases at startup and every 6 hours and SHALL download nothing until the user chooses the update; it SHALL then verify the setup's minisign signature before running it with a visible progress window.

#### Scenario: Newer release
- WHEN a newer release exists
- THEN the menu offers the update and no download starts until it is chosen

### Requirement: Per-user setup wizard
Source: #62 S1
The release SHALL ship an Inno Setup wizard `Dongleless-Setup-<version>.exe` with a language dialog for the 12 tray languages, installing per user without administrator rights into `%LOCALAPPDATA%\Programs\Dongleless` (changeable), with checked desktop-shortcut and start-with-Windows tasks, a Start menu entry and a final page that opens Dongleless.

#### Scenario: Standard user setup
- WHEN a standard user runs the setup
- THEN no UAC prompt appears and every wizard page is in the chosen language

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
Source: #62 S6
Uninstalling SHALL remove the program, shortcuts and sign-in entry, close a Connect left with a debugging port and keep `%LOCALAPPDATA%\Dongleless`; installing over 0.4 or earlier SHALL run its uninstaller first and stop if the user refuses.

#### Scenario: Old per-machine install
- WHEN an old per-machine install exists
- THEN the setup never leaves two copies

### Requirement: Installation is documented
Source: #62 S7
Both READMEs SHALL describe the wizard, updates, uninstall and the SmartScreen warning.

#### Scenario: README check
- WHEN a test reads both READMEs
- THEN neither mentions Velopack and both name the new setup

### Requirement: Winget submission of tagged releases
Source: #45 S1
`winget/` SHALL hold a neutral multi-file manifest template for `Aeternus.Dongleless`, and a `v*` tag SHALL submit the release to winget with a pinned, hash-checked Komac only when `WINGET_TOKEN` exists; `docs/winget.md` SHALL describe the manual first submission.

#### Scenario: No token
- WHEN a tag is pushed without `WINGET_TOKEN`
- THEN the winget job logs a skip and succeeds
