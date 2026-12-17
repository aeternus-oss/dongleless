# `/emet` operational specifics for dongleless

Repo-specific config the global `/emet` command reads before running any of
its 9 phases. Machine-checkable values (trunk/remote, ticket id shape,
concurrency, preflight's required files, handoff/usage thresholds) live in
[`emet.config.json`](../../emet.config.json) at the repo root, matching
`~/.claude/emet/schema/emet.config.schema.json`. This file holds the "why"
prose and everything a JSON value can't express.

## Tracker

Tracker: `github`. See [issue-tracker.md](issue-tracker.md) for the
literal calls `/emet` makes to create, read, and transition tickets here, and
[triage-labels.md](triage-labels.md) for the triage vocabulary.

## Ticket ids and branches

- Ticket id shape: `^LOV-\d+$`. `ticket.idExample` is `LOV-12`, a two-digit
  example of that shape. emet 0.25 marks the field deprecated and reads
  nothing from it.
- Worker branch: `lov-<n>-<slug>` — each worker checks this out
  itself at worktree step 0. Local-only, never pushed.
- Commit: end the commit body with a `Refs: #<issue>` line
  (`commit.trailer: Refs`, `commit.trailerPosition: body`). It links the commit
  to its ticket without closing it; the PR's `Closes #N` does the closing.
- `tracker.prReference` is not set: the schema marks it deprecated.

## Worktree setup

A worker's first action in a fresh worktree is always `git worktree lock`
with the reason the coordinator generated for it (`emet lock-reason`) —
that's built into `/emet` itself, identical in every repo, and nothing
below needs to restate it.

No bootstrap: scripts declare dependencies inline (PEP 723) and `uv` resolves them.

## Preflight

`preflight.requiredCommands` is `gh`, `uv`, `uvx` and `cargo`. The tracker needs `gh`,
and both test and lint commands need `uv`/`uvx`, so a missing one stops the
run before any worker is dispatched.

## Self-check

Commands a worker runs before considering its own change done: see
`commands.selfCheck` in `emet.config.json`.

Tests use fakes; nothing needs Windows or Bluetooth. During the Rust rewrite
(spec 35) the suites are guarded `sh -c` commands: pytest and ruff run while
`dongleless/` exists, and `cargo test`, `clippy` and `fmt --check` run once
`Cargo.toml` exists, so every wave verifies both halves. The last ticket of the
spec drops the Python half and `uv`/`uvx` from the preflight.

## Gates and budgets

`emet verify <ticket>` runs `commands.workerScopedSuite` itself after each
worker. A worker that reports green is not trusted on its word. Here the
scoped suite is the whole pytest run, which is small enough to need no
narrower scope. After a wave's branches are merged, `commands.fullSuite`
(pytest, then ruff) runs once on the integration branch, and a red result
blocks the PR and `autoChain`.
`emet gate` then makes the merge/chain decision, within the limits set in
`budgets` (`workerAttempts`, `reviewRounds`, `stallNudgeCap`). Change those
values in `emet.config.json`, and record the reason here.

`emet map` writes the codebase brief to `map.path` (default
`docs/agents/codebase.md`). Each worker brief includes only the sections
that match the ticket's edit surfaces. After an auto-merge,
`emet spec-merge` folds the spec's requirement deltas into `specs.dir`
(default `docs/specs/`). `specs.enabled` is `true`, so the behaviour each spec
shipped stays written down in the repo.

## Review, landing and alerts

- `models.reviewer.high` is `opus` at `high` effort: a high-tier review gets
  more effort than a medium one.
- `review.highRiskPaths` sends changes to `installer/`, `dongleless/ports.py`,
  `dongleless/connect.py` and `.github/rulesets/` to the high tier. These
  install drivers, drive ports and the Bluetooth connection, or guard the
  trunk, and the fake serial port in the tests cannot show every failure there.
  `.github/rulesets/` does not exist yet; the entry covers it once added. The
  Rust equivalents (`src/connect.rs`, `src/cdp.rs`, `src/win32.rs`) and
  `.github/workflows/` are listed for the same reasons.
- `validate.coupledSurfaces` pairs `dongleless/texts.py` with `README.md`:
  the README quotes what the program says, so `emet validate` rejects a plan
  that puts the README in a later wave than the texts change. The same wave,
  or the README first, passes.
- `landing.specMergeMethod` is `squash`, one commit on trunk per spec, to
  match emet, jobship, aokit and snug.
- `handoff.afterSpec` is `release`: when a spec's last wave lands, `/emet`
  opens a release PR and stops for a person to decide.
- `attention.alert` is `true`: a session that needs a decision raises one
  Orca unread mark (or `notify-send`), so an unattended run does not wait
  unnoticed.

## Concurrency

Max `concurrency.waveSize` live agents per wave, and a global
`concurrency.maxLiveWorkers` cap shared **host-wide** — by every
concurrently running `/emet` coordinator on this machine, across *every*
repo and every git worktree of every repo (e.g. several Orca worktrees of
this same repo, or an entirely unrelated repo, all draw from one pool). The
pool lives under `~/.local/state/emet/slots`, not this repo's own
`--git-common-dir`. A slot is held only while its worker is actually live —
it's released as soon as that worker reports done, not held for the rest of
the wave.

`concurrency.maxLiveWorkers` defaults to `"auto"`: derived from this host's
own cpu count and RAM rather than a fixed number, so it scales with the
machine `/emet` actually runs on instead of an arbitrary constant. A
separate memory-headroom brake also denies new slot acquisitions when
`MemAvailable` is too low, regardless of how many slots are technically free
— see `emet doctor` for this host's resolved numbers, and pin an explicit
integer here instead of `"auto"` only when there's a specific reason to cap
this repo lower than the host otherwise would. Both settings live in
`emet.config.json`. `EMET_MAX_LIVE_WORKERS` (accepting `"auto"` too) and
`EMET_RUN_IDLE_THRESHOLD_MS` still override their config counterparts when
set, same as before this repo had a config file at all.

---

Generated by `emet init` on 2026-12-16. Replace every such marker above before
running `/emet` unattended in this repo — `emet preflight` refuses to
dispatch while one remains.
