# Drop the driver: unlock Connect in memory instead of faking a dongle on a serial port

- Status: Accepted
- Date: 2026-12-17

ADR 0001 assumed Connect only unlocks when a dongle answers on a serial port, so Dongleless installed the com0com virtual port driver and served a fake dongle on it. Windows 11 24H2 and later stop trusting cross-signed kernel drivers once a PC leaves evaluation mode, which makes that driver the largest risk of the product.

A test on Windows 11 with Connect 1.9.11 (Electron 8, Chrome 80) showed the dongle only gates Connect's interface: on Windows its Bluetooth mode uses Web Bluetooth and never touches the serial port. Through the debugging port Dongleless now sets Bluetooth mode, sets `dongleConnect` and the dongle identity in memory, and hides the "checking for adapter" overlay. The toy connected and vibrated through Connect's local API with no driver and no dongle. The identity also matters for the Cam Extension, whose adapter check reads it from the same local API.

## Consequences

- No driver, no administrator rights for the program, no dependence on the Windows driver policy; the installer only removes a com0com that an older Dongleless installed.
- The program has no serial code, so `pyserial`, the fake dongle server and the virtual port pair are gone, and the tray loses its driver-related states.
- Coupling to Connect's internals grows: the unlock detects features (`hy.toy.setConnectToyMethod`, `hy.toy.serialPort`) instead of versions, but a Connect update can still break it.
- The debugging-port rule of ADR 0001 widens to the fixed writes of the unlock; Dongleless still sends no toy command.
- With the program reduced to a debugging-port client and a tray icon, the Rust rewrite chosen in ADR 0002 becomes small and is planned next.
