### Requirement: Connect can be inspected read-only
Source: #19 S11
`Dongleless.exe inspect-connect` SHALL write `%LOCALAPPDATA%\Dongleless\connect-inspection.json` without changing Connect.

#### Scenario: Inspection while running
- WHEN Connect runs under Dongleless and the command runs
- THEN the JSON exists and Connect keeps running

### Requirement: Chunked inspection and system network stack
Source: #84 S10 S23
inspect-connect SHALL read Connect's executable in chunks; update checks SHALL use WinHTTP with a GitHub-only redirect allowlist, retry at 1, 5, 15 and 60 minutes and lock the verified setup until exit.

#### Scenario: No network
- WHEN the first update check fails
- THEN the next runs about a minute later
