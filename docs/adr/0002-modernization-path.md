# Inspect Connect before choosing the runtime and dropping the driver

- Status: Accepted
- Date: 2026-12-16

com0com is the largest risk: since April 2026 Windows 11 24H2 and later stop trusting cross-signed kernel drivers once a PC leaves evaluation mode. Removing the driver may be possible by faking the dongle inside Connect, but that depends on how Connect is built. So Dongleless first ships a read-only Connect inspection, and the rewrite and driverless design wait for its report. See [the research](../research/modernization-2026.md).

## Decisions

- Rust is the intended runtime, after the inspection. Bun `--compile` is rejected: a much larger Windows binary, and node-serialport does not work under Bun on Windows with com0com. Until then the Python program is slimmed to pyserial only.
- Fluent files under `locales/` are the single source of user-facing strings, reusable from Rust.
- Inno Setup stays: MSIX cannot install drivers, and the alternatives add friction without gain.
- Code signing waits until the repository is public; the build only gets a hook for it.
