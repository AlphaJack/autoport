# Contributing

## Issues

- Describe in Issues the problem you face using the mod
- Be as detailed as possible: mod url, your game setup (launcher, runner, versions, OS)
- Steps to reproduce the issue and folder layout: what you copied and where, and what was generated
- Other mods you are using (they may be conflicting)
- Output of log files

## Pull requests

- If you know exactly where a problem is, or have a feature suggestion in mind, small focused PRs are welcome!
- The game of a PR must be a [conventional commit](https://www.conventionalcommits.org/): `type(scope): subject`.
  Types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test` and `chore`. Scopes are `core`, `cli`, `pengvin` and `vise`.
  The subject starts with a lowercase imperative verb, for example `feat(core): load rar archives`.
- Only `feat`, `fix` and `perf` will appear in the changelog.
- A breaking change gets `!` after the type or scope, and the PR body must contain "BREAKING CHANGE:" followed by what the user should do to migrate.
- A change comes with at least a test that fails or cannot run on current main. Tests may use small made-up fixtures: never the game's files, keys or offsets.
  The one exception is `crates/autoport-io/tests/game_patterns.rs`: it checks the code patterns Autoport finds at runtime against the game's executable at their 1.0.2.1 RVAs, and runs only when `AUTOPORT_GAME_EXE` names that executable.

### No game patches or hooks

Autoport is a format converter: it turns car mods into VISE packages, and VISE does everything at runtime (its files, byte ranges, table merges, entries and clones, the Luau scripts it runs, and its function hooks).
The plugins (`autoport.asi`, the PengVIn mod) only run the conversion at start, write the logs and the add-on list, and ask VISE for the engine sound hook (`register_hook`).
Don't patch or hook the game's code in Autoport: if a mod needs something VISE can't do yet, propose the feature to [VISE](https://github.com/letilav0/VISE) as an issue or pull request, link it in PLAN.md, and keep the current behaviour until it is released.
`crates/conventions/tests/conventions/hooks.rs` denies the calls that write the game's code; a feature that still does it until VISE has it is listed there (`TEMPORARY`, empty now) and in PLAN.md.

### Checks

These commands should all exit successfully before you submit a PR 

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo acyclic
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```
