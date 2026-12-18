# Privacy policy

This policy covers Dongleless, the Windows program in this repository. Last updated: 2026-12-18 (version 0.7.0).

**Dongleless collects no data.** It has no accounts, no telemetry, no analytics, no advertising and no crash reporting. The maintainer receives nothing from your PC.

## What goes over the network

Dongleless opens two kinds of connection, and no others:

- **Lovense Connect on your own PC** (`127.0.0.1`). This is how Dongleless unlocks Connect. It does not leave your PC.
- **GitHub, for updates** (`api.github.com`, `github.com` and `*.githubusercontent.com`). About 90 seconds after it starts, and then every 6 hours (sooner after a failed check), Dongleless asks GitHub for the latest release. It downloads the new setup only when you choose to install it. As with any web request, GitHub sees your IP address, and the request names the program and its version. GitHub handles that under the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Dongleless sends nothing about you or your toys.

## What stays on your PC

Dongleless writes these, and never sends them anywhere:

- A log, `%LOCALAPPDATA%\Dongleless\dongleless.log`, with one older copy. It records things like the program version, your Windows language and version, what the icon showed and errors. Errors can include folder paths, which may contain your Windows user name.
- Downloaded updates, in the same folder.
- A setup log in your Windows temporary folder, written when you install or update.
- `connect-inspection.json`, in the same folder, only if you run `inspect-connect`. It describes how Lovense Connect is installed, including its folder, which may contain your Windows user name.
- If you keep that option in the setup, an entry that starts Dongleless when you sign in to Windows.
- The language you pick in the setup, as the value `Language` under `HKEY_CURRENT_USER\Software\Dongleless` in the Windows registry. It holds only a language name, such as `es`.

Read a log or report before you share it in a bug report: anything you post on GitHub is public.

Uninstalling removes the program, the sign-in entry and the language choice. It keeps `%LOCALAPPDATA%\Dongleless`; delete that folder to remove the log and reports.

## Lovense and your toys

Dongleless is not affiliated with Lovense. It does not save or send information about your toys. Lovense Connect, the Lovense extension and Lovense's services have their own privacy policy, and what they collect is outside Dongleless.

## Questions

Open an issue in this repository. To report a security problem privately, see [SECURITY.md](SECURITY.md).
