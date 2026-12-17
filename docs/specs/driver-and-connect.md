### Requirement: Connect can be inspected read-only
Source: #19 S11
`Dongleless.exe inspect-connect` SHALL write `%LOCALAPPDATA%\Dongleless\connect-inspection.json` without changing Connect.

#### Scenario: Inspection while running
- WHEN Connect runs under Dongleless and the command runs
- THEN the JSON exists and Connect keeps running
