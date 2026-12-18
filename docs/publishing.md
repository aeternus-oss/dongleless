# Publishing the repository

These are the steps a human runs, in this order, to make `aeternus-oss/dongleless` public. Each needs an account with admin rights on the repository and the [GitHub CLI](https://cli.github.com/) signed in. No step is automated: run each one yourself and check its result before the next.

## 1. Make the repository public

```sh
gh repo edit aeternus-oss/dongleless --visibility public --accept-visibility-change-consequences
```

From the next `v*` tag on, the release workflow also publishes a build provenance attestation, which GitHub offers to public repositories.

## 2. Apply the ruleset for `main`

`.github/rulesets/main.json` requires a pull request merged by squash, requires the single `CI passed` check (the `ci-passed` job of `build.yml`, which fails when any CI job failed or was cancelled), and blocks force pushes and the deletion of `main`. Apply it with the REST API:

```sh
gh api --method POST repos/aeternus-oss/dongleless/rulesets --input .github/rulesets/main.json
```

If a ruleset named `main` already exists, update it instead. Find its ID with `gh api repos/aeternus-oss/dongleless/rulesets`, then:

```sh
gh api --method PUT repos/aeternus-oss/dongleless/rulesets/<id> --input .github/rulesets/main.json
```

Then open **Settings > Rules > Rulesets** and check that `main` is active with the `CI passed` check and squash merges only.

## 3. Enable private vulnerability reporting

`SECURITY.md` sends reports there.

```sh
gh api --method PUT repos/aeternus-oss/dongleless/private-vulnerability-reporting
```

Check it with `gh api repos/aeternus-oss/dongleless/private-vulnerability-reporting`, which must print `{"enabled":true}`.

## 4. Apply the ruleset for release tags

`.github/rulesets/tags.json` blocks moving, force-pushing and deleting any `v*` tag, so a published release always points to the commit it was built from. Apply it the same way:

```sh
gh api --method POST repos/aeternus-oss/dongleless/rulesets --input .github/rulesets/tags.json
```

If a ruleset named `tags` already exists, update it with `PUT` and its ID, as in step 2. Then check in **Settings > Rules > Rulesets** that `tags` is active for `refs/tags/v*`.

## 5. Create the `release` environment

The release workflow signs in a job that only runs in the protected `release` environment, which holds the minisign key and, later, the SignPath token. [signing.md](signing.md) (`docs/signing.md`) has the commands: create the environment for `v*` tags only, move `MINISIGN_KEY` and `MINISIGN_PASSWORD` into it, and delete the repository-level copies.

## 6. Turn on immutable releases

Once a release is published, nobody can then change its assets or move its tag.

```sh
gh api --method PUT repos/aeternus-oss/dongleless/immutable-releases
```

Check it with `gh api repos/aeternus-oss/dongleless/immutable-releases`, which must print `"enabled":true`. The workflow publishes each release with all its assets in one `gh release create`, so immutable releases do not get in its way.
