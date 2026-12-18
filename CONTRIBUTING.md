# Contributing to Dongleless

Thank you for helping. By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).

## Report a problem or suggest a change

Open an [issue](https://github.com/aeternus-oss/dongleless/issues/new/choose) and pick a form. Where to ask questions is described in [SUPPORT](.github/SUPPORT.md). Never report a vulnerability in public: follow the [security policy](SECURITY.md).

## Set up

Install [rustup](https://rustup.rs/); `rust-toolchain.toml` selects the toolchain. The program only runs on Windows, but the tests use fakes and run on Linux too. The tests that run the unlock in a fake Connect page also need `node`. The [For developers](README.md#for-developers) section of the README describes how the program is built.

## Before you open a pull request

```sh
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo clippy --workspace --target x86_64-pc-windows-msvc -- -D warnings
cargo fmt --check
cargo deny check
```

- `unsafe` code stays inside `src/win32/`, and every `unsafe` block has a `// SAFETY:` comment.
- Use the stable toolchain only.
- Dongleless sends no telemetry. A change that adds a network connection must be discussed in an issue first and recorded in the [privacy policy](PRIVACY_POLICY.md).
- After changing a dependency, regenerate `THIRD_PARTY_NOTICES.md` as the README describes.
- Text that users see is written in plain words. A change to it follows the [translation rules](README.md#translations).
- When a change matters to users, add a line under `[Unreleased]` in the [changelog](CHANGELOG.md).
- A decision that is hard to reverse gets an [ADR](docs/adr/README.md).

## Commits and pull requests

Work on a branch; `main` only changes through pull requests. Titles of commits and pull requests are a [gitmoji](https://gitmoji.dev/) with a [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) type, in English, such as `fix: 🐛 keep the icon after Explorer restarts`. Keep one logical change per commit. CI must pass before a pull request is merged.

## License

Contributions are released under the [MIT License](LICENSE).
