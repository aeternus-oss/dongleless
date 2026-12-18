# Switch Connect to Bluetooth at runtime, without modifying it

- Status: Accepted; the com0com driver it required was dropped by ADR 0003
- Date: 2026-12-16

Connect only unlocks when a dongle answers, but it can drive toys over the PC's Bluetooth by itself. Dongleless therefore fakes just enough of the dongle and switches Connect to Bluetooth through its debugging port, instead of patching Connect or relaying toy commands over our own Bluetooth code.

Connect 1.9.11's Bluetooth mode is incomplete on Windows: a toy card's switch still asks the dongle to connect, and the cards never learn that a Bluetooth toy connected. Dongleless repairs both in the running program's memory. So a Bluetooth search can start from the user's click on a card switch; Dongleless still starts none on its own and sends no toy command.

## Consequences

- Connect's files and shortcuts stay untouched.
- While Connect runs, the debugging port (127.0.0.1 only) lets another local program control it.
- The com0com virtual port driver was required (no longer: see ADR 0003), and a Connect update can break the runtime switch.
