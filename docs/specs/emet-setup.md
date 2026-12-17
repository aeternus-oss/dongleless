### Requirement: High-tier review effort
Source: #15 S1

#### Scenario: High-tier diff
- WHEN a diff is assessed as high risk
- THEN the reviewer is opus at high effort

### Requirement: High-risk paths
Source: #35 S5

#### Scenario: Connection code changes
- WHEN a diff touches `src/connect.rs`, `src/cdp.rs`, `src/win32.rs`, `installer/`, `.github/workflows/` or `.github/rulesets/`
- THEN it is assessed as high tier

### Requirement: Texts and README coupling
Source: #35 S3

#### Scenario: README planned after the texts
- WHEN a plan puts the `README.md` ticket in a later wave than the `locales/en/tray.ftl` ticket
- THEN `emet validate` fails

### Requirement: Release after a spec
Source: #15 S4

#### Scenario: Spec lands
- WHEN a spec's last wave lands
- THEN a release PR is left for a person to decide

### Requirement: Decision alerts
Source: #15 S5

#### Scenario: Session needs a decision
- WHEN a session enters needs-decision
- THEN one Orca unread mark or desktop notification is raised

### Requirement: Priority labels
Source: #15 S6

#### Scenario: Priority ordering
- WHEN tickets carry `Priority:` labels
- THEN they are dispatched from Critical down to Low

### Requirement: Codebase map
Source: #15 S8

#### Scenario: Worker brief
- WHEN a worker is dispatched
- THEN it receives the sections of `docs/agents/codebase.md` for its edit surfaces

### Requirement: Living specs
Source: #15 S9

#### Scenario: Spec finishes
- WHEN a spec's last wave lands
- THEN its requirements are merged into `docs/specs/`

### Requirement: Verification suites
Source: #35 S1

#### Scenario: Worker finishes
- WHEN `emet verify` runs
- THEN it runs `cargo test`, `clippy` and `fmt --check`

### Requirement: Ticket commit reference
Source: #15 S11

#### Scenario: Worker commits
- WHEN a worker commits
- THEN the body ends with a `Refs:` line for its ticket

### Requirement: Squash landing
Source: #15 S12

#### Scenario: Spec PR lands
- WHEN a spec PR is merged
- THEN trunk gets one squashed commit

### Requirement: Documented settings
Source: #15 S13

#### Scenario: Reading the agent docs
- WHEN a reader opens `docs/agents/`
- THEN the settings and the reason for each are described

### Requirement: Build commands are required
Source: #35 S1

#### Scenario: cargo missing
- WHEN `gh` or `cargo` is missing from PATH
- THEN `emet preflight` fails and names it
