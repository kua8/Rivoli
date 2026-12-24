# Contributing to Rivoli

Thanks for wanting to help. Bug reports, ideas and pull requests are all welcome.

## Before you start

- **Found a bug?** Fill in the [bug report](https://github.com/sonder-studio/Rivoli/issues/new?template=bug_report.yml). It asks for what happened, the setting it is about, and your Rivoli and Windows version.
- **Want to send a pull request for a new feature?** Please [suggest it](https://github.com/sonder-studio/Rivoli/issues/new?template=feature_request.yml) first so we can agree on it before you spend time on it. Bug fixes and documentation fixes can go straight to a pull request.

## Setting up

You need Windows 11, [Rust](https://rustup.rs/) and the Visual Studio C++ build tools.

```bash
git clone https://github.com/sonder-studio/Rivoli.git
cd Rivoli
cargo run
```

CI runs these, so run them before you push:

```bash
cargo build --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo test --workspace --locked
```

The ignored tests are not part of CI. Some of them change real settings on your PC for a moment and put them back, so read a test before you run it.

To try a release build, run `cargo build --release`. The exe is `target/release/Rivoli.exe`. While it is in there it keeps its history in `Rivoli-data` beside it, away from the Rivoli you really use.

## Pull requests

- Keep one change per pull request. A small, focused change is reviewed much faster.
- Say what changed and why, and which Windows version you tested on.
- If you add or change a setting, switch it in the real app, check that Windows really changed, and switch it back.
- Keep code comments to a minimum. Match the style of the code around your change.
- Do not commit build output or your own settings.
- Write the title as a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/): `fix(display): keep the refresh rate after a restart`. The description starts lowercase and has no period at the end. The types are `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore` and `revert`.
- CI checks the title, then builds, lints and tests the code on Windows. It runs by itself for people in [`.github/VOUCHED.td`](.github/VOUCHED.td). For anyone else it waits until a maintainer adds the `run-ci` label, and the pull request is marked `unverified` until it has been looked at.

## License

Rivoli is licensed under the [GPLv3](LICENSE). By sending a pull request you agree that your contribution is released under the same license.
