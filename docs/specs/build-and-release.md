### Requirement: Release workflows are hardened
Source: #42 S4
Workflows SHALL use SHA-pinned actions, least privilege, a tag-only release job and a pinned `vpk` version.

#### Scenario: Workflow audit
- WHEN zizmor runs
- THEN it reports no findings

### Requirement: Releases are verifiable
Source: #42 S4
A `v*` tag SHALL publish the Velopack setup, packages and feeds, SHA256SUMS, an SBOM and a provenance attestation.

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

### Requirement: Per-user Velopack setup
Source: #42 S1
The release SHALL be a Velopack setup that installs per user without administrator rights, creates a Start Menu entry and starts the tray.

#### Scenario: Standard user install
- WHEN a standard user runs the setup
- THEN no UAC prompt appears and the tray icon starts

### Requirement: Velopack lifecycle hooks
Source: #42 S2
The Velopack call SHALL be the first statement of `main`; installing SHALL write the HKCU Run value pointing at the stub and uninstalling SHALL remove it and close Connect.

#### Scenario: First statement
- WHEN a test reads `src/main.rs`
- THEN the first statement of `main` is the Velopack call

### Requirement: Updates only on request
Source: #42 S3
The tray SHALL check GitHub Releases at startup and every 6 hours, and SHALL download nothing until the user chooses the update; a failed check SHALL change nothing visible.

#### Scenario: Newer release
- WHEN a newer release exists
- THEN the menu offers the update and no download starts until it is chosen

### Requirement: Upgrade instructions
Source: #42 S5
Both READMEs SHALL tell users of 0.4 or earlier to uninstall it once before installing the Velopack setup.

#### Scenario: Both languages
- WHEN a test reads both READMEs
- THEN each has the upgrade note
