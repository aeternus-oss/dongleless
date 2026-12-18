# Agent guide

Dongleless is a Windows tray program in Rust (`src/`) with build tasks in the `xtask` crate. Users are not technical.

## Read first

- [Glossary](GLOSSARY.md): use these words.
- [Codebase map](docs/agents/codebase.md) and [documentation index](docs/README.md).
- [Architecture decisions](docs/adr/README.md): do not contradict one without saying so.
- [Contributing](CONTRIBUTING.md): checks, commit format and pull requests.

## Checks

```sh
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo clippy --workspace --target x86_64-pc-windows-msvc -- -D warnings
cargo fmt --check
```

## Rules

- Never push to `main`; work on a branch and open a pull request.
- `unsafe` only inside `src/win32/`, each block with a `// SAFETY:` comment.
- Stable toolchain; GitHub Actions pinned by commit SHA.
- No telemetry, and no network connection the [privacy policy](PRIVACY_POLICY.md) does not describe.
- Never change GitHub settings or rulesets; a person applies them.
- Code, comments, commits and docs are in English; user-facing text is in plain words.
- Regenerate `THIRD_PARTY_NOTICES.md` when dependencies change.
