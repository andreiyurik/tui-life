# Life

A control panel for your life in the terminal: a Bullet Journal, goals, habits, health, money and a library, stored as plain text that an LLM can read and change.

## Run

```sh
scripts/fetch-opentui.sh
cargo build --release
target/release/life --demo
```

`life --demo` uses sample data in a temporary folder. `life` alone uses `~/life`, which it creates on the first change. `?` lists every key.

## First setup

An empty Life starts with a few questions: your main goal, a habit, your body, your currency, your accounts, your regular payments and your assistant. `Enter` skips a question, `Esc` goes back, and nothing is saved before the last page. One `u` takes the whole setup back. To answer again, press `s` and choose "First setup".

## Pages

| Key | Page | What it shows |
| --- | --- | --- |
| `1` | Cockpit | One gauge per area, today, and what needs you |
| `2` | Journal | One day, the calendar and what comes later. `v` shows the whole month |
| `3` | Goals | Progress against the pace you need, with a forecast |
| `4` | Health | Weight, body fat and tape measurements with targets |
| `5` | Money | Net worth, accounts, budgets, bills and transactions |
| `6` | Library | Books, films and articles |
| `7` | Review | The week in numbers and three questions |

`f` shows only the most important task. `a` adds anything: `Call Anna tomorrow`, `weight 82.4`, `coffee 4 usd #food`, `book Dune`. While you type, Life suggests commands, days, accounts, categories, goals and past expenses: `Tab` takes the first one, `Down` and `Up` pick another, and `Tab` on an empty line lists every command. A command typed on the Russian layout by mistake, such as `цушпре 82`, is offered as `weight 82`. `Space` does the main action for the selected line, `i` edits it, `u` undoes the last change. Hotkeys follow the position of the key, so they work the same on a Russian layout.

## Tasks

One line sets everything about a task: `Write the report ~work/website #writing !high for 45m tomorrow`.

| Part | Meaning |
| --- | --- |
| `~work`, `~work/website` | List, and a section in it. A new name makes a new list |
| `#writing` | Tag. The word of a goal, such as `#launch`, links the task to that goal |
| `!high` `!medium` `!low`, or `!1` `!2` `!3` | Priority. A lone `!` at the start makes it the top task of the day |
| `for 45m`, `for 1h30m` | How long it takes |
| `at 15:00`, `at 15:00-16:30` | When you plan to do it. A time at the very start makes an event |
| `@fri`, `@01-15`, `@2027-03`, `@someday` | Day, month or no date |

`A` adds subtasks to the selected task, one after another, until `Esc`. Finishing a task finishes its subtasks. `e` shows every field, with details of several lines. `list Work: To do, Waiting` makes a list with sections. Tasks without a date wait under "Later" in the Journal; `t` brings one to today.

## Calendar

Each day shows what waits there: `○` event, `•` task, `▲` payment or goal deadline, `×` done.

| Mouse | What it does |
| --- | --- |
| Click a day | Opens it |
| Click the open day again | Adds something on it |
| Drag a task onto a day | Moves it there |
| Point at a day | Tells what is planned |
| Wheel, `‹` and `›` | Shows another month and keeps the open day |

| Key | What it does |
| --- | --- |
| `Tab` | Goes to the calendar and back to the lists |
| `h` `j` `k` `l` | Day and week, when the calendar is chosen |
| `[` `]` | Previous and next month |
| `gd` | Goes to a day you type: `fri`, `15`, `15 jan`, `2027-03`, `+10` |
| `m` | Moves the selected task: choose a day, `Enter` |
| `v` | The whole month with titles, and back |
| `t` | Today, when the calendar is chosen |

What you add in the Journal goes to the open day unless you name another one. Expenses and measurements are never saved in the future.

## Assistant

`s` chooses who answers:

| Choice | What it needs | Where your questions go |
| --- | --- | --- |
| Claude Code | The Claude Code app, signed in, and the adapter below | Anthropic, on your Claude plan |
| OpenCode | The OpenCode app | The service you connected in OpenCode |
| Claude API | A key from the Claude Console | Anthropic, paid by use |
| Other API | OpenAI, OpenRouter or another service with the OpenAI protocol, and its key | That service |
| Local model | Ollama, LM Studio or llama.cpp running, with a model that can use tools | Nowhere, unless the model you choose runs in the cloud |

Keys are kept in the password storage of the computer through `secret-tool`, never in `~/life`. `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` and `OPENROUTER_API_KEY` work too. A key is sent only over https or to a server on your own network. "Ask before every change" makes small additions wait for your `Enter` as well.

`c` opens a chat with the assistant beside the page. It knows the page and the selected line, so `Move this to Friday` works.

- Small things are saved at once and shown in the chat: tasks, notes, measurements, books, moving or finishing a task. `u` on the page undoes them.
- Money, goals, deletions and rewritten text wait for you: `Enter` saves, `Esc` refuses, and a typed answer such as `it was 13.50` asks for a better version.
- The agent has only Life's own tools. It cannot run commands, open files or browse.

`Enter` sends, `Alt+Enter` starts a new line, `PageUp` and `PageDown` scroll, `Ctrl+C` stops the answer, `Esc` goes back to the page and a second `Esc` closes the chat.

| Command | What it does |
| --- | --- |
| `/morning` | Plans today in three steps |
| `/week` | Looks back at the week and saves your review |
| `/new` | Starts a new conversation |
| `/agent` | Chooses who answers: `claude`, `opencode`, `claude-api`, `api` or `local` |
| `/model` | Chooses the model |
| `/settings` | Opens the same settings as `s` |

The adapter for Claude Code:

```sh
npm install --prefix ~/.local/share/life/agents/claude @agentclientprotocol/claude-agent-acp
```

What the assistant reads to answer you, including health and money, goes where the table says. Claude Code and OpenCode also keep their own history of the conversation.

With the Claude API, Life uses Claude Opus 5.6 unless you choose another model. When Claude declines a question for safety reasons, the API may answer it with another Claude model.

## Commands

```sh
life today
life show money
life add "coffee 4 usd #food"
life due --notify
life ledger > life.journal
life guide
```

`life due --notify` sends a desktop notification only when something is due: a bill, a deadline, the weekly review, a tape measurement or old account balances. `life ledger` exports the money as an hledger journal. `life guide` prints the instructions for an LLM assistant, and `life apply` lets it write many changes at once, all or nothing.

## Parts

- `crates/life-core`: data, validation, undo, quick add, habit strength, money, health and the views of every page
- `crates/life`: the `life` command, for you and for an LLM
- `crates/life-agent`: the connection to agents over the Agent Client Protocol, the built-in agent for APIs and local models, the tools they get and the rules for asking you
- `crates/life-tui`: the OpenTUI interface
- `crates/life-mobile`: the same rules for the phone, through UniFFI
- `android`: the Android app, Kotlin and Jetpack Compose

## Data

Every change is one JSON line in `~/life/events/<device>/<year-month>.jsonl`:

```json
{"id":"2026-12-27T09:12:03.123Z/0/desktop","by":"me","do":"set","kind":"entry","ref":"k3f9a2xq","fields":{"text":"Call Marta"}}
```

A device writes only to its own folder, so copying folders between devices never causes a conflict. All devices combine the same events in the same order. When two devices change the same field, the newest change wins and the older one stays in the file.

`life schema` prints every kind and its fields. `life check` finds damaged lines. `LIFE_DIR` changes the data folder and `LIFE_DEVICE` the device name.

## Test

```sh
cargo test --workspace
cargo test -p life-core --test areas -- --ignored
cargo clippy --workspace --all-targets
```

The ignored test compares account balances with hledger, which has to be installed.

To try a real agent on sample data without the interface:

```sh
cargo run -p life-agent --example talk -- claude "How much did I spend on food?"
cargo run -p life-agent --example talk -- local "How much did I spend on food?"
```

## Android

The phone is for adding and checking quickly: Today, Calendar, Money, Health and Library, with the same one-line quick add as the terminal. It needs Android 9 or newer. It has no internet permission, so its data stays on the phone until sync exists. The data uses the same `events/<device>/<year-month>.jsonl` files.

You need Java 21, the Android SDK with `platforms;android-37.2` and `ndk;28.2.13676358`, and two Rust targets:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
echo "sdk.dir=$HOME/Android/Sdk" > android/local.properties
cd android
./gradlew :app:assembleRelease
adb install -r app/build/outputs/apk/release/app-release.apk
```

The release APK is for 64-bit ARM phones and is signed with this computer's debug key. An update has to be signed with the same key, or Android asks you to uninstall the app first, which deletes its data.

To test, start an emulator or connect a phone. The device tests delete the app's data, so do not run them on the phone you use:

```sh
cargo test -p life-mobile
cd android
./gradlew :app:testDebugUnitTest :app:lintDebug
ANDROID_SERIAL=emulator-5554 ./gradlew :app:connectedDebugAndroidTest
```
