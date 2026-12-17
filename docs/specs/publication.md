### Requirement: The repository can be recreated clean
Source: #49 S1
`cargo xtask recreate-repo` SHALL copy labels, issues and pull requests (as issues) with the same numbers, comments and states into an empty repository, rewriting identity text from a rule file, and SHALL refuse a non-empty target.

#### Scenario: Dry run
- WHEN it runs with `--dry-run` against a fake `gh`
- THEN it prints the planned creations in number order and writes nothing

### Requirement: The recreated repository is audited before publication
Source: #49 S2
`cargo xtask recreate-repo --audit` SHALL check history, authors, issues, comments and releases against patterns from an uncommitted rule file, and `docs/recreate.md` SHALL list the human steps in order.

#### Scenario: Runbook order
- WHEN a test reads `docs/recreate.md`
- THEN the steps appear in order, ending with deleting the old repository

### Requirement: Publication policy and protections
Source: #49 S3
Both READMEs SHALL carry a "Code signing policy" section that claims no signature, `SECURITY.md` SHALL list no personal email, `.github/rulesets/main.json` SHALL require the workflow job names as status checks, and a gitleaks workflow SHALL scan the full history.

#### Scenario: Required checks exist
- WHEN a test reads the ruleset and the workflows
- THEN every required check is the name of a job
