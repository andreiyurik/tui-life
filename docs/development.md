# Development

The parts of the code and the tests. [All guides](README.md)

## Parts

- `crates/life-core`: data, validation, undo, quick add, habit strength, money, health and the views of every page
- `crates/life`: the `life` command, for you and for an LLM
- `crates/life-tools`: the tools an assistant gets, the rules for asking you and the words of a question. It knows no network, socket, program or environment, so a phone can use it too
- `crates/life-agent`: the connection to agents over the Agent Client Protocol, the built-in agent for APIs and local models, the MCP server and the way to the open window where you are asked
- `crates/life-tui`: the OpenTUI interface
- `crates/life-sync`: the code that joins two devices and the exchange between them
- `crates/life-mobile`: the same rules for the phone, through UniFFI
- `android`: the Android app, Kotlin and Jetpack Compose

## Test

```sh
cargo test --workspace
cargo test -p life-core --test areas -- --ignored
cargo test --release -p life-core --test statistics -- --ignored --nocapture
cargo clippy --workspace --all-targets
```

`life-tools` has to build for a phone as well. This needs only the Rust target from [the Android guide](android.md):

```sh
cargo build -p life-tools --target aarch64-linux-android
```

The first ignored test compares account balances with hledger, which has to be installed. The second measures how long three years of events take.

To try a real agent on sample data without the interface:

```sh
cargo run -p life-agent --example talk -- claude "How much did I spend on food?"
cargo run -p life-agent --example talk -- local "How much did I spend on food?"
```

To see how well a model works with Life, 24 questions with known answers run on sample data. Every model but a local one has to be allowed with `--paid`:

```sh
cargo run -p life-agent --example ask -- local all
cargo run -p life-agent --example ask -- claude-api all --paid
```
