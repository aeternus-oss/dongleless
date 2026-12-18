### Requirement: Publication policy and protections
Source: #49 S3
Both READMEs SHALL carry a "Code signing policy" section that claims no signature, `SECURITY.md` SHALL list no personal email, `.github/rulesets/main.json` SHALL require the workflow job names as status checks, and a gitleaks workflow SHALL scan the full history.

#### Scenario: Required checks exist
- WHEN a test reads the ruleset and the workflows
- THEN every required check is the name of a job

### Requirement: Repository settings as code
Source: #84 S29
Repository settings and labels SHALL be files, checked read-only by cargo xtask repo-settings-check.

#### Scenario: Drift
- WHEN immutable releases are off
- THEN the check reports it

### Requirement: Community files and documentation indexes
Source: #84 S21 S30 S31
The repository SHALL hold the community files and issue forms, and tests SHALL keep the ADR and docs indexes and both README structures consistent.

#### Scenario: Unindexed ADR
- WHEN an ADR is added without an index line
- THEN the test fails
