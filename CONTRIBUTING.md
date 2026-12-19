# Contributing to macbgapps

Thank you for your help. Bug reports, ideas and pull requests are welcome.

## Report a bug or ask for a feature

Open an issue with the matching template. For a bug, give your macOS version, the command or the click that failed, and the output of `macbgapps list --json --source <source>` for the item (remove private names first).

## Send a change

1. Fork the repo and make a branch from `main`.
2. Make the change. Keep it small and on one topic.
3. Add or update a test. The core tests run on recorded command output in `crates/core/tests/fixtures/`: add a fixture folder with a `commands.json` for a new case. Do not call real `launchctl`, `docker`, `crontab` or `osascript` from a test.
4. Run the checks:

   ```sh
   cargo fmt --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

5. If the change touches a switch, run `scripts/smoke.sh` on your Mac. It uses only a throwaway `com.macbgapps.test.*` LaunchAgent.
6. Open a pull request and fill in the template.

## Rules

- Never test a switch on a job, container, cron line or Login Item that you depend on.
- Every action that changes the system must ask for confirmation, write a line to `actions.log`, and keep what it needs to undo the change.
- Items that need admin rights stay read-only.

## License of contributions

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as in the [README](README.md#license), without any additional terms or conditions.

## Code of conduct

This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
