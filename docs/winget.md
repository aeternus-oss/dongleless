# Publishing to winget

Dongleless is published to [winget](https://learn.microsoft.com/windows/package-manager/) as `Aeternus.Dongleless` with [Komac](https://github.com/russellbanks/Komac). On each `v*` tag, the `winget` job of `.github/workflows/build.yml` runs after the GitHub Release and opens a pull request to `microsoft/winget-pkgs` with `komac submit`, from the templates in `winget/`. It does so only when the repository secret `WINGET_TOKEN` exists; without it, the job logs that winget was skipped and succeeds.

Komac 2.17.2 cannot read a setup built with Inno Setup 7.1 (`komac new` and `komac update` stop with "newer than the maximum supported version"), so nothing here analyses the setup. `.github/winget-manifest.sh` fills the templates of `winget/` (version, installer and `locale.en-US` files; winget-pkgs no longer accepts singleton manifests) with a release's version and checksum, and `komac submit` sends them. The release workflow does that on each tag; the first submission is run by hand, in the steps below.

## 1. Create a classic token with `public_repo`

Komac needs a **classic** personal access token: with a fine-grained token it cannot open the pull request to `microsoft/winget-pkgs`.

1. Sign in to GitHub with the account that will open the winget pull requests.
2. Open **Settings > Developer settings > Personal access tokens > Tokens (classic)** and choose **Generate new token (classic)**.
3. Give it a name such as `winget`, an expiration date, and only the `public_repo` scope.
4. Copy the token. GitHub shows it once.

The same token is used for the first submission and, as `WINGET_TOKEN`, by the release workflow. When it expires, the `winget` job fails until you replace the secret.

## 2. Fork `microsoft/winget-pkgs`

With the same account, fork [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) and keep the name `winget-pkgs`. Komac commits the manifests to that fork and opens the pull request from it.

## 3. Submit the first version by hand with `komac submit`

The first version submitted must be **0.5.0 or later**. Dongleless 0.4 and earlier installed per machine under another AppId, while the template and every later version install per user (`Scope: user`); a 0.4 entry would describe an installer that winget then could not upgrade.

1. Wait until the GitHub Release of that version is published, with `Dongleless-Setup-<version>.exe` and `SHA256SUMS`.
2. Install Komac (`winget install komac` on Windows, or a binary from its [releases](https://github.com/russellbanks/Komac/releases)).
3. Store the token: `komac token add`.
4. In a checkout of the tag or later, write the manifests and check them:

   ```sh
   curl -fLO https://github.com/aeternus-oss/dongleless/releases/download/v0.5.0/SHA256SUMS
   bash .github/winget-manifest.sh 0.5.0 SHA256SUMS manifests
   ```

   The installer manifest must have `InstallerType: inno`, `Scope: user`, the release asset URL, the `ProductCode` of `installer/dongleless.iss` followed by `_is1`, and an `InstallerSha256` that matches the setup's line in `SHA256SUMS`. Keep the text neutral, as in the template.
5. Run `komac submit manifests`. Komac prints the manifests, asks for confirmation and opens the pull request from your fork.
6. Follow the pull request until it is merged: sign Microsoft's contributor licence agreement if the bot asks, answer the moderators and fix what the validation pipeline reports.

## 4. Add the `WINGET_TOKEN` secret

Once `Aeternus.Dongleless` is in winget-pkgs, add the token to the repository so that each later tag submits its version:

```sh
gh secret set WINGET_TOKEN --repo aeternus-oss/dongleless
```

Paste the token when asked. From the next `v*` tag on, the `winget` job downloads a pinned, SHA-256 checked Komac, fills the templates with that release's checksum and runs `komac submit`. Add the secret only after the first pull request is merged, so that no second new-package pull request is opened.

## Risks

- **Moderation may reject the package.** winget-pkgs moderators review every new package. They may refuse it because it carries a third-party name (Lovense Connect), because the setup is unsigned (no code signing certificate, so SmartScreen and the validation pipeline do not know the publisher), or because Dongleless restarts Lovense Connect with a debugging port and talks to it through that port. Answer with the README: Dongleless is independent, changes no Lovense file, installs no driver and sends no toy commands. Nothing in this repository depends on the package being accepted.
- **A silent install creates the desktop shortcut and the start with Windows entry.** winget runs the Inno Setup setup silently, so the wizard's two checked tasks apply: a desktop shortcut and a `Run` entry that starts Dongleless each time the user signs in. Users who do not want them delete the shortcut and turn off the `Dongleless` entry under **Task Manager > Startup apps**.
- **A leftover per machine 0.4 install raises a UAC prompt.** If Dongleless 0.4 or earlier is still installed per machine in `C:\Program Files\Dongleless`, the setup runs its uninstaller first, and Windows asks for administrator permission (UAC), even during a winget install. If the user declines, the setup stops and winget reports a failure.
- **Uninstall keeps the data folder.** `winget uninstall Aeternus.Dongleless` runs the Inno Setup uninstaller, which leaves `%LOCALAPPDATA%\Dongleless`, which holds the log, in place. Users delete it by hand if they want it gone.
