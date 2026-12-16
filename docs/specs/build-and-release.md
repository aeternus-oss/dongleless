### Requirement: Tray uses the Win32 API directly
Source: #19 S5
The tray SHALL use ctypes, with a status line, Quit and in-memory icons.

#### Scenario: Explorer restart
- WHEN Explorer restarts
- THEN the icon returns with the current state

### Requirement: Connect processes are handled with ctypes
Source: #19 S6
Finding, reading, killing and waiting for Connect processes SHALL use ctypes, skipping access-denied and helper processes.

#### Scenario: Debugging port
- WHEN Connect runs with `--remote-debugging-port=9333`
- THEN `running()` reports 9333 for the main process only

### Requirement: Pyserial is the only runtime dependency
Source: #19 S7
The build SHALL ship pyserial as its only runtime dependency, without UPX, and CI SHALL report onedir and installer sizes.

#### Scenario: CI build
- WHEN CI builds
- THEN the summary shows both sizes and the smoke test exits 2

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
