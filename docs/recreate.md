# Recreating the repository

These are the human steps to move the project into a fresh repository whose issues, pull
requests, comments and releases carry no personal identifier. `cargo xtask recreate-repo`
does the copying and the audit; everything else is done by hand, in this order.

`OWNER` stands for the account that owns the repository. Nothing in this runbook, in the
task or in its tests names a real person or account.

## Before you start

- Install `gh` and sign in with `gh auth login` as the project account, never as a
  personal account: every issue, comment, label and release the copy creates is authored
  by the account you are signed in as. Check it with `gh api user --jq .login` and make
  sure the login it prints is the project account.
- Run `gh auth setup-git` so `git push` uses the same credentials.
- Write the rule file outside the repository (for example in your home folder). Never
  commit it. Each line is one of:
  - `FROM => TO`: every `FROM` in titles, bodies, comments, reviews, labels and release
    notes becomes `TO`, and `FROM` is also an audit pattern.
  - a bare pattern: only the audit looks for it.
  - a blank line, or a comment starting with `#`.

  Rewrites are literal and case-sensitive, so list each spelling you need. The audit
  ignores ASCII case. Add your personal account names and addresses as bare patterns so
  the audit also catches them as authors.

## Steps

1. **Run the copy into a new private repository.** Create an empty private repository,
   for example `OWNER/dongleless-new`, without a README, license or `.gitignore`. Preview
   the copy first, then run it:

   ```
   cargo xtask recreate-repo --source OWNER/dongleless --target OWNER/dongleless-new --rules ~/recreate-rules.txt --dry-run
   cargo xtask recreate-repo --source OWNER/dongleless --target OWNER/dongleless-new --rules ~/recreate-rules.txt
   ```

   The task refuses a target that already has issues, pull requests, releases or commits
   (exit code 2). It first disables GitHub Actions on the target, so pushing the `v*` tags
   cannot start the release workflows. Then it copies the labels, then every issue and pull
   request in number order as an issue with the same number (pull request reviews and
   inline review comments become comments), then pushes `main` and the tags, then
   republishes the release notes without binaries. It writes about once per second and
   waits out rate limits, so a large repository takes a while.

2. **Run the audit.** It checks the history and annotated tags, commit authors, labels,
   issues, comments, reviews and releases, and the account that wrote each of them,
   against every pattern of the rule file:

   ```
   cargo xtask recreate-repo --audit --rules ~/recreate-rules.txt --target OWNER/dongleless-new
   ```

   It exits 0 with no hits and 1 with hits. Never edit a hit in place: GitHub keeps the
   edit history of bodies and comments and the old title in its timeline. On any hit, fix
   the rule file, delete the target, and run the copy again into a fresh empty repository,
   then audit that one. Go on only when the audit exits 0.

3. **Rename the old repository** `OWNER/dongleless` to `dongleless-old`.

4. **Rename the new repository** `OWNER/dongleless-new` to `dongleless`.

5. **Restore the settings that do not travel with the copy.** The repository ID changes,
   so restore by hand:
   - Re-enable Actions (Settings, Actions, General), only now that the copy and the audit
     are done;
   - Actions secrets and variables (and environment secrets and variables);
   - Dependabot (version updates, security updates and alerts);
   - GitHub App installations that had access to the old repository;
   - private vulnerability reporting.

6. **Check the remotes.** In the local clone and in every worktree, run `git remote -v` and
   make sure `origin` points to `OWNER/dongleless`. Fetch once to confirm it works.

7. **Delete the old repository** `OWNER/dongleless-old`, last, and only after
   explicit confirmation that every step above is done and the new repository is complete.
   This cannot be undone.
