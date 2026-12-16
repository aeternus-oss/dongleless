# Switch Connect to Bluetooth at runtime, without modifying it

Connect only unlocks when a dongle answers, but it can drive toys over the PC's Bluetooth by itself. Dongleless therefore fakes just enough of the dongle and switches Connect to Bluetooth through its debugging port, instead of patching Connect or relaying toy commands over our own Bluetooth code.

## Consequences

- Connect's files and shortcuts stay untouched.
- While Connect runs, the debugging port (127.0.0.1 only) lets another local program control it.
- The com0com virtual port driver is required, and a Connect update can break the runtime switch.
