# Coding standards

macbgapps does not keep a separate standards file. The rules are in these places.

- [CONTRIBUTING.md](CONTRIBUTING.md): the checks to run (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`), the test rules (fixtures, no real `launchctl`, `docker`, `crontab` or `osascript` in a test) and the "Rules" section (confirmation, `actions.log`, undo data, read-only admin items).
- [CLAUDE.md](CLAUDE.md): the "Safety" section (test only on `com.macbgapps.test.*` agents).
- [.github/workflows/ci.yml](.github/workflows/ci.yml): the CI gate that enforces the checks above.
