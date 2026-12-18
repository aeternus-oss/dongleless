# Keep the Windows program self-contained and lean on the stable toolchain

- Status: Accepted
- Date: 2026-12-17

A clean Windows lacks the Visual C++ runtime, and a user who sees "VCRUNTIME140.dll was not found" has no way forward. The program also carried libraries for work Windows or the build can do.

`Dongleless.exe` links the C runtime statically. Translations are compiled into static tables at build time, so the Fluent crates are no runtime dependency. The update check uses WinHTTP, which follows the system proxy, instead of `ureq` and `native-tls`.

Nightly-only size options (`build-std`, `panic=immediate-abort`) and UPX are rejected: the gain is small, nightly builds are not what users should receive, and packed executables trigger antivirus warnings.

## Consequences

- The program grows slightly from the static runtime and shrinks from the removed libraries.
- The redirect allowlist and timeouts of the updater become Dongleless code instead of library defaults.
- An invalid `.ftl` file fails the build instead of showing up at run time.
