### Requirement: A blocked com0com is reported after installing it
Source: #19 S10
The installer SHALL install com0com without consulting the Windows driver policy, and report a block from the device's problem code (`DriverBlocked`, tray `blocked`).

#### Scenario: Windows blocks com0com
- WHEN the com0com device reports a problem after installation
- THEN the installer shows `DriverBlocked` and the tray says the driver is blocked

### Requirement: Connect can be inspected read-only
Source: #19 S11
`Dongleless.exe inspect-connect` SHALL write `%LOCALAPPDATA%\Dongleless\connect-inspection.json` without changing Connect.

#### Scenario: Inspection while running
- WHEN Connect runs under Dongleless and the command runs
- THEN the JSON exists and Connect keeps running
