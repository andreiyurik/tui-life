# Life: a life dashboard in your terminal that your AI assistant can use too

**Tasks, goals, habits, health, money and books in one place, for people who live in a terminal.** Everything is plain text on your own computer. You work with it by keyboard, by mouse, or by telling an LLM what happened.

<p>
<img alt="Linux x86-64" src="https://img.shields.io/badge/Linux-x86--64-7aa2f7">
<img alt="Android 9 or newer" src="https://img.shields.io/badge/Android-9%2B-9ece6a">
<img alt="Written in Rust" src="https://img.shields.io/badge/Rust-1.94.1%2B-ff9e64">
<img alt="Works with MCP" src="https://img.shields.io/badge/MCP-server%20built%20in-bb9af7">
<img alt="No account, no telemetry" src="https://img.shields.io/badge/account-none-565f89">
<a href="#licence"><img alt="Licence: AGPL-3.0-only" src="https://img.shields.io/badge/licence-AGPL--3.0--only-73daca"></a>
</p>

![A tour of Life, a terminal life dashboard: the day, big goals as mountains, money as a river, the journal, health, books, the weeks of a life and projects](docs/media/life-terminal-dashboard-tour.webp)

⭐ If you like the idea, a star helps other people find it.

[Try it](#try-it-with-sample-data) · [The pages](#a-look-around) · [LLM first](#made-for-an-llm-from-the-start) · [How it works](#how-it-works) · [Phone](#on-your-phone) · [State](#where-it-stands) · [All guides](docs/README.md)

## Why

- **One place.** This morning's task is a step of a goal, the goal needs money, and a habit keeps it going. In five apps nobody sees that.
- **Yours.** One folder of plain text on your computer.
- **An assistant that really works with it,** and asks before anything that matters.
- **Calm.** One main thing a day. Big goals are never "late". `u` takes back whatever just happened.

## Try it with sample data

You need [Rust](https://rustup.rs) 1.94.1 or newer, a C compiler, `curl` and `unzip`, and a terminal with true color. Life is built and used on Linux x86-64.

```sh
git clone https://github.com/andreiyurik/tui-life.git
cd tui-life
scripts/fetch-opentui.sh
cargo build --release
target/release/life --demo
```

You get the life of somebody who builds a booking page for small harbours beside client work. Break things: the samples are gone when you close it. `1` to `0` open the pages, `?` lists every key, `q` leaves.

For your own data in `~/life`, leave out `--demo`.

## A look around

### Write it the way you say it

Press `a` anywhere. Life shows what it understood before you save.

![Typing "Call Olga on friday at 15:00 for 20m", "coffee 4.50" and "weight 80.9" into Life: it becomes a task, an expense and a measurement](docs/media/quick-add-natural-language.webp)

### Big goals are mountains

Six short questions, and only the first needs an answer. The mountain grows while you type.

![A new big goal in Life: the answers to six questions turn "Sail around Greece" into a mountain with a sailing boat on its top](docs/media/big-goal-becomes-a-mountain.webp)

And one day you stand on top.

![A big goal is reached: the climber raises a flag on the summit and fireworks go off in the terminal](docs/media/goal-reached-fireworks.webp)

### Money is a river

What came in, where it went and what stays. Scroll over the river to light up one stream.

![Income flows into categories as a river in the terminal, one stream after another lights up, a budget that is over is red](docs/media/money-river-cash-flow.webp)

### And the rest of a life

<table>
<tr>
<td width="50%"><a href="docs/media/bullet-journal-notebook.webp"><img alt="A bullet journal as an open notebook with tasks, notes, habits and a small month" src="docs/media/bullet-journal-notebook.webp"></a><br><b>Journal.</b> An open notebook: today on the left, what comes on the right.</td>
<td width="50%"><a href="docs/media/small-goals-and-habits.webp"><img alt="A small goal as a path to a flag, with a habit tracker below" src="docs/media/small-goals-and-habits.webp"></a><br><b>Small goals and habits.</b> Where you are, where today is, and when you arrive at this pace.</td>
</tr>
<tr>
<td><a href="docs/media/health-measures.webp"><img alt="A figure on a scale with sleep, endurance, strength, waist, weight and blood pressure" src="docs/media/health-measures.webp"></a><br><b>Health.</b> Few numbers, each with one next step. By hand or from a Garmin watch.</td>
<td><a href="docs/media/weekly-review-life-in-weeks.webp"><img alt="A weekly review beside a grid of all weeks of a life" src="docs/media/weekly-review-life-in-weeks.webp"></a><br><b>Review.</b> Your week, three questions, and its place among the weeks of your life.</td>
</tr>
<tr>
<td><a href="docs/media/projects-kanban-board.webp"><img alt="A Kanban board of projects: idea, active, waiting, done" src="docs/media/projects-kanban-board.webp"></a><br><b>Projects.</b> Their next steps on a board, their files on a desk.</td>
<td><a href="docs/media/library-books-and-films.webp"><img alt="A bookcase with books to read, films to watch and finished ones with stars" src="docs/media/library-books-and-films.webp"></a><br><b>Library.</b> What you read now, what waits, and one thing to remember from each.</td>
</tr>
<tr>
<td><a href="docs/media/calendar-time-blocks.webp"><img alt="A calendar in the terminal with time blocks for three days" src="docs/media/calendar-time-blocks.webp"></a><br><b>Calendar.</b> Time blocks you drag with the mouse, from a day to a year.</td>
<td><a href="docs/media/focus-timer-sun.webp"><img alt="Monk mode, a timer drawn as a sun that sinks while the round goes by" src="docs/media/focus-timer-sun.webp"></a><br><b>Monk mode.</b> One task and a timer. The round is a sun, and it sets.</td>
</tr>
</table>

[All guides, page by page](docs/README.md).

## Made for an LLM from the start

Say what happened. The assistant finds the right records and changes them with Life's own tools. Small things are saved at once, big ones wait for you.

![How the assistant works: you say it, your assistant uses only the tools of Life, small changes are saved at once, money, goals and deletions wait for your Enter, every change is one line in a plain text log, and u takes it back](docs/media/how-the-assistant-works.svg)

![In Life an assistant moves a task to Friday at once, then asks before it saves an expense; one key takes it back](docs/media/ai-assistant-asks-before-money.webp)

<sub>The answers in this recording come from a small script, so no model is shown. The tools, the question and the undo are the real program.</sub>

**Choose who answers.** Nothing is connected until you do.

| In Life, press `c` | Your questions go to |
| --- | --- |
| Claude Code | Anthropic, on your Claude plan or key |
| OpenCode | The service you connected there |
| Claude API | Anthropic, paid by use |
| OpenAI, OpenRouter and others with the same protocol | That service |
| Ollama, LM Studio or llama.cpp | Nowhere, unless the server is on another computer or the model is one that Ollama runs in its cloud |

**Already have an assistant?** `life mcp --setup` prints what to copy into Claude Desktop, Claude Code or another MCP app. It gets the same tools and the same rules, and its big changes wait for you inside Life.

- **It sees** your day, tasks, goals, habits, projects and books, and a note about you if you write one. The overview it starts with leaves money and health out until you ask about them.
- **Life never gives it** your keys, the contents of your files, the full address of a link, or the place you set for sunset times.
- **It cannot** say yes to its own question, or undo a change of yours.

What an assistant reads goes to the company behind its model. With a model on your own computer it stays there. [More about the assistant](docs/assistant.md).

## How it works

Every change is one line of text that is only ever added. The pages, the undo and the sync are all made from this log. `life backup` makes a checked copy, `life restore` goes back to it and `life export` writes everything as Markdown: [how it works](docs/data-and-backup.md#copy-and-restore).

![Where your data lives: everything you write is plain text in one folder, keys and views stay on this computer, and something leaves only when you ask an assistant, join a device or connect Garmin](docs/media/where-your-data-lives.svg)

Life goes online only for what you connect. The log is not encrypted on disk: programs that run as you can read it, like your other files.

### Phone and laptop meet without a server of ours

`life devices add` shows a code, the phone scans it, and from then on each side gives the other the lines it lacks.

![How a phone and a laptop sync: each writes its own log, new lines go both ways encrypted from device to device, and a public relay helps them meet](docs/media/how-devices-sync.svg)

They find each other through [iroh](https://www.iroh.computer) and the public relays of n0, its makers. Without a direct way a relay also carries the encrypted data. It cannot read it, but it sees the internet addresses of your devices, when they talk and how much. Both have to be on at the same time. [More about sync](docs/devices-and-sync.md).

## On your phone

![The Android app of Life: today with the one thing and habits, big goals as mountains, one goal, money as a river, and health](docs/media/android-app-screens.webp)

![A big goal reached on the phone: the last steps up the mountain, the flag, fireworks and how long the way took](docs/media/phone-goal-reached.webp)

The Android app shows what matters now and takes one line at a time. It works alone and offline, or joins your laptop and passes what you say or write to the assistant there. For that the laptop needs `life sync` and an open Life. So far it is tested in an emulator with Android 17, not yet on a real phone, and you build it yourself. [How to build it](docs/android.md).

## Where it stands

Life is young, version 0.1.0. It is built and tested on Linux x86-64.

- **Works:** every page above, undo, search, reminders, the assistant in Life and over MCP, sync, the Android app in an emulator, with requests to the assistant of the laptop.
- **Not yet:** ready-made downloads, macOS and Windows.
- **Next:** the phone app and its speech on a real phone.

Life is not a doctor and not a bank: it counts what you tell it.

Everything in detail is in [the guides](docs/README.md). Found a fault or have an idea? [How to help](CONTRIBUTING.md). A security hole? [Report it privately](SECURITY.md).

## Licence

Life is free software under the [GNU AGPL, version 3 only](LICENSE). You may use it for anything, and what you write in it stays yours. If you change Life and give your version to others, or let them use it over a network, you have to offer them its source under the same licence.

Copyright (C) 2026 Andrei Yurik. [Work of others in Life](THIRD-PARTY.md).

---

If Life made you want to climb something, [leave a star](https://github.com/andreiyurik/tui-life) so that the next person finds it too.
