# Signing releases

A release carries two kinds of signature:

- **minisign**: `Dongleless-Setup-<version>.exe.minisig`. An installed Dongleless checks it before it runs an update. Every release has it; a tag without the key fails.
- **Authenticode**: the Windows signature on `Dongleless.exe`, its uninstaller and the setup, which SmartScreen and antivirus programs look at. It is made by [SignPath Foundation](https://signpath.org/) and switches on by itself once the repository variable `SIGNPATH_ORGANIZATION_ID` exists. Until then each release is an unsigned build: the `sign` job writes an "Unsigned build" notice and the release still publishes.

These are the steps Andry runs by hand. Agents never change these settings.

## How the release workflow signs

`.github/workflows/build.yml` on a `v*` tag:

1. `build` builds and tests the program and the setup. It holds no secret.
2. `tag on main` fails the release when the tagged commit is not on `main`, before anything is signed.
3. `Sign the program and the setup with SignPath` (job `authenticode`) runs only when `SIGNPATH_ORGANIZATION_ID` is set. Inno Setup signs its uninstaller while it compiles, so a first ISCC run hands the unsigned uninstaller over, SignPath signs it together with `Dongleless.exe`, a second ISCC run packs both into the setup, and SignPath signs the setup.
4. `sign` runs in the `release` environment. It checks out the tagged commit, builds `xtask` without any cache, downloads the setup (the Authenticode signed one when there is one), and only then reads `MINISIGN_KEY` in the one step that signs. It never runs anything the build job made.
5. `Publish the release` publishes what `sign` signed.

## 1. Create the `release` environment

Create it, allow only `v*` tags to deploy to it, and move the minisign key into it:

```sh
gh api --method PUT repos/aeternus-oss/dongleless/environments/release --input - <<'JSON'
{"deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}}
JSON
gh api --method POST repos/aeternus-oss/dongleless/environments/release/deployment-branch-policies -f name='v*' -f type=tag
gh secret set MINISIGN_KEY --env release < minisign.key
gh secret set MINISIGN_PASSWORD --env release
gh secret delete MINISIGN_KEY
gh secret delete MINISIGN_PASSWORD
```

`minisign.key` is the secret key whose public key `src/update.rs` embeds. Leave `MINISIGN_PASSWORD` empty for a key without a password. In **Settings > Environments > release** you can also add yourself as a required reviewer, so every release waits for your approval before it is signed.

## 2. Apply to SignPath Foundation

SignPath Foundation signs open source projects for free with a certificate issued to "SignPath Foundation". Its [terms](https://signpath.org/terms) ask for:

- a public repository under an OSI license (Dongleless is MIT) with a release already published;
- builds made by CI from this repository, which the workflow does;
- MFA on the GitHub and SignPath accounts;
- named author, reviewer and approver roles and a code signing policy, which both READMEs already have.

Apply through the form on [signpath.org](https://signpath.org/) and wait for approval.

## 3. Set up the SignPath project

In the SignPath organization the Foundation gives you:

1. Create the project `dongleless` and link it to the GitHub repository as a trusted build system.
2. Create the signing policy `release-signing`, with yourself as approver.
3. Create the artifact configuration `program`. The workflow uploads a ZIP with the program and its uninstaller:

   ```xml
   <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
     <zip-file>
       <pe-file path="Dongleless.exe"><authenticode-sign/></pe-file>
       <pe-file path="Uninstaller.exe"><authenticode-sign/></pe-file>
     </zip-file>
   </artifact-configuration>
   ```

4. Create the artifact configuration `setup`:

   ```xml
   <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
     <zip-file>
       <pe-file path="Dongleless-Setup-*.exe"><authenticode-sign/></pe-file>
     </zip-file>
   </artifact-configuration>
   ```

5. Create an API token for a user with submitter rights on `release-signing`.

## 4. Turn signing on

Add the organization ID as a repository variable and the token as a secret of the `release` environment:

```sh
gh variable set SIGNPATH_ORGANIZATION_ID --body <organization id>
gh secret set SIGNPATH_API_TOKEN --env release
```

The next `v*` tag runs the SignPath job; each signing request waits for your approval in SignPath. Then update the READMEs: their code signing policy still says releases carry no code signature.

To turn signing off again, delete the variable with `gh variable delete SIGNPATH_ORGANIZATION_ID`.

## Fallback: Certum open source certificate

If SignPath Foundation declines, Certum sells an Open Source Code Signing certificate (about 69 EUR a year, issued to "Open Source Developer, <your name>"), best in its SimplySign cloud variant. Its signing needs the SimplySign app and a one-time code, so it does not fit this unattended workflow as is: the `authenticode` job would have to call `signtool.exe` with that certificate through the same ISCC sign tool instead of SignPath. Open an issue for that change before you buy one.
