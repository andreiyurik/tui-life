# Contributing

Faults, ideas and small fixes are welcome. For something larger, open an issue first, so that no evening is wasted.

## Build and test

```sh
scripts/fetch-opentui.sh
cargo build
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

Clippy should have no warnings. The phone app has its own steps in [the Android guide](docs/android.md), and the parts of the code are in [the development guide](docs/development.md).

## Keep away from your real data

`life` without options opens `~/life`. While you work on the code, use sample data or a folder of its own:

```sh
target/debug/life --demo
LIFE_DIR=/tmp/life-try/data XDG_STATE_HOME=/tmp/life-try/state target/debug/life
```

The first line forgets everything when you close it. The second keeps it in `/tmp/life-try`.

## Rules of the code

- **No comments.** Names, types and structure carry the meaning.
- **A requirement goes into the name of its test,** like `req_birth_030_a_first_step_always_leads_to_its_goal`.
- **One action of the user is one change,** so one `u` takes it back.
- **The log only grows.** Older files have to stay readable. Do not store what can be counted from the rest.
- **Keys and mouse can do the same.** New keys go into the list in `crates/life-tui/src/keys.rs`, so the help and other keyboard layouts know them.
- **Tests do not depend on today.** They drive the real interface or the real program where they can.
- **Words are plain and short.** If the behaviour changes, its guide in `docs/` changes too.

A pull request says what changes for the user and how you checked it. Branches are rebased, not merged. Code written with an assistant is fine when you have read and tested it.

## Licence

What you contribute is under the licence of Life, [AGPL-3.0-only](LICENSE). Send only what you have the right to give.
