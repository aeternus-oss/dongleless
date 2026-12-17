# Privacy policy

Dongleless collects no data about you. It has no account, no analytics, no telemetry and no crash reporting, and its maintainer receives nothing from your PC.

## What goes over the network

Dongleless opens only these connections:

- **Lovense Connect, on your own PC** (`127.0.0.1`). Dongleless uses this to unlock Connect. It never leaves your PC.
- **GitHub, to check for updates.** About 90 seconds after it starts and then every 6 hours, Dongleless asks GitHub for the latest release. If a check fails, it tries again sooner. It reaches only `api.github.com`, `github.com` and `*.githubusercontent.com`.
- **GitHub, to download an update.** This happens only after you choose the update in the icon's menu.

As with any web request, GitHub receives your IP address and basic details about the request. Dongleless adds nothing about you or your toys. GitHub handles that information under the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

Lovense Connect is a separate program from Lovense, with its own privacy policy. Dongleless is not affiliated with Lovense and does not control what Connect sends.

## What stays on your PC

Dongleless keeps these files in `%LOCALAPPDATA%\Dongleless`:

- `dongleless.log`: what the program did, such as its version, your language and Windows build, status changes and errors.
- Downloaded updates.
- `connect-inspection.json`: a description of the Lovense Connect program, written only when you run the `inspect-connect` command.

Nothing in that folder is sent anywhere. If you attach a file to a bug report, read it first: it can contain folder paths that include your Windows user name, and anything you post in a public issue can be seen by everyone.

Uninstalling Dongleless keeps that folder. Delete it yourself if you want it gone.

## Changes and questions

Changes to this policy are made in this file, so its history is public. For questions, open an issue in this repository. To report a security problem, see [SECURITY.md](SECURITY.md).
