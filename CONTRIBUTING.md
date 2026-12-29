# Contributing

## Issues

- Describe in Issues the problem you face using the mod
- Be as detailed as possible: mod url, your game setup (launcher, runner, versions, OS)
- Steps to reproduce the issue and folder layout: what you copied and where, and what was generated
- Other mods you are using (they may be conflicting)
- Output of log files

## Pull requests

- If you know exactly where a problem is, or have a feature suggestion in mind, small focused PRs are welcome!
- The title of a PR must be a [conventional commit](https://www.conventionalcommits.org/): `type(scope): subject`.
  Types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test` and `chore`. Scopes are `core`, `cli`, `pengvin` and `vise`.
  The subject starts with a lowercase imperative verb, for example `feat(core): load rar archives`.
- Only `feat`, `fix` and `perf` will appear in the changelog.
- A breaking change gets `!` after the type or scope, and the PR body must contain "BREAKING CHANGE:" followed by what the user should do to migrate.
- A change comes with at least a test that fails or cannot run on current main. Tests may use small made-up fixtures: never the game's files, keys or offsets.

### Checks

These commands should all exit successfully before you submit a PR 

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo acyclic
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```
