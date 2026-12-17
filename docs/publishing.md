# Publishing the repository

These are the steps a human runs, in this order, to make `aeternus-oss/dongleless` public. Each needs an account with admin rights on the repository and the [GitHub CLI](https://cli.github.com/) signed in. No step is automated: run each one yourself and check its result before the next.

## 1. Audit the repository

Run the audit with the rule file you keep outside the repository. It is never committed, since it lists the patterns to look for.

```sh
cargo xtask recreate-repo --audit --rules <path-to-rules-file> --target aeternus-oss/dongleless
```

It checks the history, the commit authors, the issues, the comments and the releases. Stop here until it reports nothing.

## 2. Make the repository public

```sh
gh repo edit aeternus-oss/dongleless --visibility public --accept-visibility-change-consequences
```

From the next `v*` tag on, the release workflow also publishes a build provenance attestation, which GitHub offers to public repositories.

## 3. Apply the ruleset for `main`

`.github/rulesets/main.json` requires a pull request, requires the `zizmor`, `build` and `secrets` checks, and blocks force pushes and the deletion of `main`. Apply it with the REST API:

```sh
gh api --method POST repos/aeternus-oss/dongleless/rulesets --input .github/rulesets/main.json
```

If a ruleset named `main` already exists, update it instead. Find its ID with `gh api repos/aeternus-oss/dongleless/rulesets`, then:

```sh
gh api --method PUT repos/aeternus-oss/dongleless/rulesets/<id> --input .github/rulesets/main.json
```

Then open **Settings > Rules > Rulesets** and check that `main` is active with the three checks.

## 4. Enable private vulnerability reporting

`SECURITY.md` sends reports there.

```sh
gh api --method PUT repos/aeternus-oss/dongleless/private-vulnerability-reporting
```

Check it with `gh api repos/aeternus-oss/dongleless/private-vulnerability-reporting`, which must print `{"enabled":true}`.
