### Requirement: Publication policy and protections
Source: #49 S3
Both READMEs SHALL carry a "Code signing policy" section that claims no signature, `SECURITY.md` SHALL list no personal email, `.github/rulesets/main.json` SHALL require the workflow job names as status checks, and a gitleaks workflow SHALL scan the full history.

#### Scenario: Required checks exist
- WHEN a test reads the ruleset and the workflows
- THEN every required check is the name of a job
