### Requirement: High-tier review effort
Source: #15 S1

#### Scenario: High-tier diff
- WHEN a diff is assessed as high risk
- THEN the reviewer is opus at high effort

### Requirement: High-risk paths
Source: #15 S2

#### Scenario: Connection code changes
- WHEN a diff touches `dongleless/connect.py`, `dongleless/ports.py`, `installer/` or `.github/rulesets/`
- THEN it is assessed as high tier

### Requirement: Texts and README coupling
Source: #15 S3

#### Scenario: README planned after the texts
- WHEN a plan puts the `README.md` ticket in a later wave than the `dongleless/texts.py` ticket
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

### Requirement: Required commands
Source: #15 S7

#### Scenario: uv missing
- WHEN `uv` or `uvx` is missing from PATH
- THEN `emet preflight` fails and names it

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
Source: #15 S10

#### Scenario: Worker finishes
- WHEN `emet verify` runs
- THEN it runs the pytest suite, and the integration branch also runs ruff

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
