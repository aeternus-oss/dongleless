# Architecture decision records

Each record states one decision, why it was taken and what follows from it. Every record has a `- Status:` and a `- Date:` line under its title and a line in this index; `cargo test -p xtask --test docs` checks both.

| ADR | Decision | Status |
| --- | --- | --- |
| [0001](0001-switch-connect-to-bluetooth-without-modifying-it.md) | Switch Connect to Bluetooth at runtime, without modifying it | Accepted, amended by 0003 |
| [0002](0002-modernization-path.md) | Inspect Connect before choosing the runtime and dropping the driver | Accepted |
| [0003](0003-drop-the-driver-by-unlocking-connect-in-memory.md) | Drop the driver and unlock Connect in memory | Accepted |
| [0004](0004-lean-windows-runtime.md) | Keep the Windows program self-contained and lean on the stable toolchain | Accepted |
