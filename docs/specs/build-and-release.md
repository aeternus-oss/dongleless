### Requirement: Release workflows are hardened
Source: #19 S8
Workflows SHALL use SHA-pinned actions, least privilege, a tag-only release job and a hash-pinned Inno Setup 7.

#### Scenario: Workflow audit
- WHEN zizmor runs
- THEN it reports no findings

### Requirement: Releases are verifiable
Source: #19 S9
A `v*` tag SHALL publish the installer, SHA256SUMS, an SBOM and a provenance attestation.

#### Scenario: Tagged release
- WHEN a tag is pushed
- THEN `gh attestation verify` passes on the installer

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

### Requirement: The installer ships the Rust binary
Source: #35 S6
The installer SHALL install `Dongleless.exe` version 0.4.0, and CI SHALL run the installed program with `--version`.

#### Scenario: Installer smoke test
- WHEN CI builds the installer
- THEN the installed `.exe` prints `0.4.0`
