### Requirement: Driver policy is checked before installing com0com
Source: #19 S10
`Dongleless.exe setup check` SHALL exit 3 when the enforced driver policy is active and com0com is not working, else 0; the installer then shows `DriverPolicyEnforced` and skips com0com and the port pair.

#### Scenario: Enforced policy without com0com
- WHEN the policy is enforced and com0com is absent
- THEN com0com setup never runs

### Requirement: Connect can be inspected read-only
Source: #19 S11
`Dongleless.exe inspect-connect` SHALL write `%LOCALAPPDATA%\Dongleless\connect-inspection.json` without changing Connect.

#### Scenario: Inspection while running
- WHEN Connect runs under Dongleless and the command runs
- THEN the JSON exists and Connect keeps running
