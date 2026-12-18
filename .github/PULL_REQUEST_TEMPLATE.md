## What and why

## Checks

- [ ] `cargo test --workspace`
- [ ] `cargo clippy --workspace -- -D warnings`
- [ ] `cargo clippy --workspace --target x86_64-pc-windows-msvc -- -D warnings`
- [ ] `cargo fmt --check`
- [ ] `cargo deny check`
- [ ] `THIRD_PARTY_NOTICES.md` regenerated if dependencies changed
- [ ] `CHANGELOG.md` updated under `[Unreleased]` if users will notice the change
