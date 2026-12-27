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
| `2` | Tasks | Your lists, their tasks as a list, a board, a matrix or a timeline, and everything about the selected task |
| `3` | Calendar | Your time in blocks: a day, 3 days, a week, a month, a year, or a list of what comes |
| `4` | Journal | One day, a small month and what comes later. `v` opens the day in the Calendar |
| `5` | Goals | Progress against the pace you need, with a forecast |
| `6` | Health | Weight, body fat and tape measurements with targets |
| `7` | Money | Net worth, accounts, budgets, bills and transactions |
| `8` | Library | Books, films and articles |
| `9` | Review | The week in numbers and three questions |

`f` shows only one task and times the work on it. `a` adds anything: `Call Anna tomorrow`, `weight 82.4`, `coffee 4 usd #food`, `book Dune`. While you type, Life suggests commands, days, accounts, categories, goals and past expenses: `Tab` takes the first one, `Down` and `Up` pick another, and `Tab` on an empty line lists every command. A command typed on the Russian layout by mistake, such as `цушпре 82`, is offered as `weight 82`. `Space` does the main action for the selected line, `i` edits it, `u` undoes the last change. Hotkeys follow the position of the key, so they work the same on a Russian layout.

## Find anything

`/` or `Ctrl+K` opens one window over any page. Type a few letters and choose with the arrows:

- **Things**: tasks open and done, subtasks, details, notes, events, lists, sections, folders, filters, tags, goals, habits, books, accounts, bills, payments, reviews. `Enter` goes to the thing itself, wherever it is, also when it is folded, done or archived.
- **Commands**: everything that works at this moment, with its key at the right, and every page, view and setting.
- **Days**: `12 jan`, `tomorrow` or `next friday` opens that day in the Calendar or the Journal.

Words may come in any order and in parts. Typing mistakes are forgiven when nothing fits better, and so is the wrong keyboard layout: `цщкл` finds Work. `Tab` or a right click shows what else you can do with a thing, `Ctrl+D` finishes a task and `Ctrl+T` plans it for today without leaving the window. An empty field shows what you opened lately. `Esc` brings you back to where you were.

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
| `@mon..fri`, `@01-05..01-09` | The first and the last day of something longer |

`A` adds subtasks to the selected task, one after another, until `Esc`. Finishing a task finishes its subtasks. `e` shows every field, with details of several lines. `list Work: To do, Waiting` makes a list with sections. Tasks without a date wait under "Later" in the Journal; `t` brings one to today.

## The Tasks page

The left column has Today, Tomorrow, Next 7 days, Inbox, All and Done, then your filters, your lists in their folders and your tags. The middle column has the tasks of the chosen one, the right column has everything about the selected task. `h` `l`, `Tab` and a click move between them. `Enter` goes in, `Esc` goes back. A window narrower than 118 columns shows two of the three, and one narrower than 86 shows one.

`a` adds to what is chosen: to the list and the section of the selected task, to today, or with the tag. The line below says where it goes. Paste several lines to add several tasks at once.

| Key | What it does |
| --- | --- |
| `J` `K` | Moves the task by hand, also into the next section |
| `M` | Moves it to another list or section. Type a new name to make one, `work/Waiting` makes a section |
| `p` `#` | Priority and tags |
| `V`, then `j` `k` | Marks several tasks. The next key changes all of them, and one `u` takes it back |
| `S` | Groups and sorts. Every list remembers its own choice |
| `z` `Z` | Folds a group, a folder or the subtasks, and all groups |
| `{` `}` | Previous and next group |
| `w` | Carries the task: `j` `k` choose the place, `Enter` puts it there, `Esc` cancels |
| `v` | The next view of the list |

`Space`, `m`, `t`, `>`, `n`, `!`, `A`, `e` and `dd` work as on the other pages. `M`, `p` and `#` work there too, and `gl` opens a task from another page in its list.

In the right column `Enter` changes the selected line in place and `dd` takes it away. In the details `Enter` starts a new line, and `Esc` or a click elsewhere saves. When the text changed on another device meanwhile, both versions are kept.

With a list selected in the left column:

| Key | What it does |
| --- | --- |
| `o` | New list |
| `i` `p` `M` | New name, color, folder |
| `A` | New section. On the name of a section `i` renames it, `J` `K` move it, and `dd` removes it but keeps its tasks |
| `J` `K` | Moves the list up and down |
| `dd` | Archives the list, or deletes it and moves its tasks to the Inbox |

### Your own filters

A filter is a smart list you make yourself, such as "Work this week": it shows every open task that fits all you chose. Press `O` among the lists, or click `+ Filter`. Then choose lists or folders, tags, a priority, dates, words in the title, whether it repeats and whether it has a length. The title of the window counts the tasks that fit. "Save this search as a filter" in the search window makes one of what you typed, with `#tag`, `~list` and `!high` as its parts.

All four views, groups and sorting work on a filter like on a list, and it remembers its own. A task added there gets what the filter asks for when that is clear: its one list, its tag, a priority, today. A task dropped on a filter is changed as little as possible to fit. When something can't fit, the line at the bottom says why. A filter whose list is gone shows `!` and no tasks, never all of them.

| Key | What it does |
| --- | --- |
| `O` | New filter |
| `e` | Changes what it asks for |
| `i` `p` `J` `K` | New name, color, place |
| `dd` | Removes the filter, its tasks stay |

`dd` or a right click on Today, Tomorrow, Next 7 days, Inbox, All, Done or a tag chooses whether it stands there always, only when it is not empty, or never. Search still finds what is hidden.

| Mouse | What it does |
| --- | --- |
| Click the box | Finishes the task |
| Click a task, then click it again | Selects it, then opens it |
| Drag a task | To another place, a section, a day, a list, a filter or a tag |
| `Ctrl`+click, `Shift`+click | Marks one more, or everything between. Many terminals keep `Shift`+click for themselves |
| Right click | Shows what you can do |

## Board, Matrix and Timeline

List, Board, Matrix and Timeline stand at the top right of the Tasks page. `v` goes to the next one, a click opens any of them. Every list remembers its own view, and the selected task stays selected. All four show the same tasks, so the usual keys work everywhere, `Enter` opens the details, and one `u` takes back any move.

### Board

The columns are the groups of the list: its sections when it has them, otherwise its days. `S` groups by section, date, priority, list or tag.

| Key | What it does |
| --- | --- |
| `h` `l` `j` `k` | The column beside, the next card |
| `J` `K` | Moves a card within its column |
| `w` | Carries a card: `h` `j` `k` `l` choose the place, also in another column, `Enter` puts it there |
| `a` | Adds a card at the end of the column, or at its top when the name of the column is selected |
| `z` | Shows and hides the column of finished tasks |
| `A` | On the name of a column in one of your lists: a new column, which is a new section |
| `i` `J` `K` `dd` | On the name of a section: renames it, moves it right and left, removes it and keeps its tasks |

A card changes only what its column stands for: its section, day, priority, list or tag. Dragging does the same, and a line shows where the card will land. `+` beside the name of a column adds a card at its top. When there are more columns than fit, `‹ 2 more` and `3 more ›` show the others.

### Matrix

Four fields sort the open tasks of the list. Important means high or medium priority, or the top task of the day. Urgent means late, due today or within 2 days.

| Key | What it does |
| --- | --- |
| `w`, or a drag | Puts a task into another field. Its priority changes, and its day only when that is needed. The line below says what changed |
| `a` | Adds a task that belongs to the field |
| `S` | Changes the rule of the field: priorities, how near the date is, lists, tags and the name. "Back to usual" takes it all back |
| `z` | Shows the tasks that no field holds. The line at the top counts them |

### Timeline

Tasks are bars from their first to their last day. A repeating task shows its next date.

| Key | What it does |
| --- | --- |
| `J` `K` | A day later and earlier |
| `+` `-` | A day longer and shorter |
| `w` | Carries it: `h` `l` `+` `-` choose the days, `Enter` puts it there |
| `<` | Takes its day away |
| `(` `)` | Closer and farther: days, weeks, months |
| `[` `]` | Earlier and later days |
| `gd` | Goes to a day you type |
| `P` | Shows and hides "To plan", the tasks without a day |

Drag a bar to move it, or one of its ends to change the first or the last day. Drag over an empty place to add a task with exactly those days. Drag a task from "To plan" onto a day, or back to take its day away.

## Repeating

`every` in the line makes a task or an event come back: `Water the plants every 3 days`.

| Words | When it comes back |
| --- | --- |
| `every day`, `every weekday`, `every weekend` | Daily, Monday to Friday, Saturday and Sunday |
| `every mon, thu`, `every 2 weeks`, `every second fri` | On chosen days of the week, every other week |
| `every month on 5`, `every month on last day` | On a day of the month. The 31st is the last day of a shorter month |
| `every last fri`, `every first mon` | On the last or the first such day of the month |
| `every 3 months`, `every year on 03-08` | Every few months, once a year |
| `after finishing`, as in `every 2 months after finishing` | Counted from the day you really did it |
| `until 2027-06-01`, `for 10 times` | Where it ends. Without them it never does |

A quiet `↻` marks the row. `Space` finishes the task for its day, which stays there as done, and moves it to the next date with its subtasks open again. A task finished late goes to the next date after today, never to a pile of missed ones. An event that is over moves on by itself.

| Key | What it does |
| --- | --- |
| `n` | Skips one date |
| `m`, then `Enter` or `e` | Moves only this one, or every one from here on |
| `e`, then `Ctrl+O` or `Enter` | Changes only this one, or every one |
| `dd` | Stops it. What is done stays |

The Calendar shows the dates ahead. They can be moved, changed or skipped, and finished only when their day comes.

## Reminders

`remind` in the line sets one or several: `Call Olga at 15:00 remind 10m`, `Pay the tax @fri remind 1d, 9:00`. A reminder is a length before the start (`10m`, `2h`, `1d`), `on time`, or a clock time on that day (`9:00`) or a day before (`1d 18:00`). `♪` marks the row.

While Life is open, a small window shows the reminder as soon as you are not typing and no form is open. Until then it waits as one line at the bottom.

| Key | What it does |
| --- | --- |
| `Space` | Done |
| `1` `2` `3` `4` | Reminds again in 5 minutes, 15 minutes, an hour or tomorrow at 9:00 |
| `Esc` | Dismisses it, `0` dismisses all of them |

While Life is closed, `life remind` stays running and sends desktop notifications. It tells each reminder once, also when Life is open at the same time. What came while the computer slept is told once after waking, if it is less than a day old and still matters. To start it with your desktop:

```sh
mkdir -p ~/.config/systemd/user
life remind --service > ~/.config/systemd/user/life-remind.service
systemctl --user daemon-reload
systemctl --user enable --now life-remind.service
```

`systemctl --user disable --now life-remind.service` takes it back. Notifications need `notify-send`.

## The Calendar page

Day, 3 days, Week, Month, Year and Agenda stand at the top right. `v` goes to the next one, a click opens any of them, and Life remembers the last one. When the window is too small for a view, the nearest one that fits is shown until there is room again.

In Day, 3 days and Week a block is as long as the thing takes and has the color of its list. A thing with a time and no length is drawn as half an hour. Things without a time stand in the "all day" row at the top, together with payments, goal deadlines and things of several days. The hours before 7 and after 21 are folded into one line each until something is in them.

| Mouse | What it does |
| --- | --- |
| Drag a block | To another time or day. The new time is shown while you drag |
| Drag its lower edge | Makes it longer or shorter |
| Drag over an empty time | Adds something with exactly that time and length |
| Drag into the "all day" row, or out of it | Takes the time away, or gives one |
| Click an empty time, then click it again | Chooses it, then adds something there |
| Click a block, then click it again | Chooses it, then opens its details |
| Double click a day in Month or Year | Opens it |
| Right click | Shows what you can do |
| Wheel | Scrolls the hours, or turns the month and the year |

A drag moves by the rows you see: 30 minutes in a usual window, 15 in a tall one. `J` and `K` always move by 15.

| Key | What it does |
| --- | --- |
| `h` `l` | Day before and after |
| `j` `k` | The next thing or free time of the day |
| `{` `}` | The previous and next thing, also on other days |
| `J` `K` | 15 minutes later and earlier, for a block or for the chosen time |
| `+` `-` | 15 minutes longer and shorter. For something without a time, a day |
| `w` | Carries it: `h` `j` `k` `l` `J` `K` choose the place, `Enter` puts it there |
| `<` | Takes its day away |
| `[` `]` | Previous and next period |
| `gd` | Goes to a day you type: `fri`, `15`, `15 jan`, `2027-03`, `+10` |
| `t` | Now, when nothing is chosen |
| `Enter` | Opens a thing, or a day in Month and Year. `Esc` goes back |
| `z` | Opens and folds the night hours |
| `P` | Shows and hides "To plan" |
| `S` | Chooses what is shown: lists, finished things, payments, deadlines, focus time |

`a` adds at the chosen day and time, and the line below says so. What you type wins: `15:00 Call Anna @fri` goes to Friday. `Space`, `m`, `M`, `p`, `#`, `!`, `>`, `n`, `i`, `e` and `dd` work as on the Tasks page. `J J J` is one change, so one `u` takes it back. When something repeats, Life asks whether to move only this one or every one.

"To plan" lists the tasks without a day and those left from earlier. Drag one onto a time or a day, or choose it and press `Enter`: it goes to the chosen time, and the next one goes right after it. Drag a block back there to take its day away. In a small window the list takes the place of the hours until you choose a task.

## Focus and the timer

`f` on a task or a habit opens Focus with that one, and `Enter` starts a round of 25 minutes. The time left stands in the header of every page, and a click on it brings you back. `Esc` leaves Focus, and the time goes on.

| Key | What it does |
| --- | --- |
| `Enter` | Starts, pauses and goes on. At the end of a round it takes the break, at the end of a break it starts the next round |
| `Space` | Finishes the task and saves the time so far |
| `+` `-` | 5 minutes more or less, for this round |
| `0` | Stops and saves the time |
| `b` `n` | Takes a break now, skips the break |
| `f` | Another task or habit, or none. The time is split between them |
| `v` | Rounds, or a stopwatch that counts up |
| `s` | Lengths of rounds and breaks, the rounds before the long break, and whether the next one starts by itself |
| `Tab` | Statistics and back |

The end of a round does not interrupt you: a notification comes, the sign in the header lights up, and the time counts on until you take the break or go on. That extra time belongs to the round. `u` takes back a saved round. Less than 2 minutes is not saved.

A running round survives closing Life. When Life opens again after its end, the round counts with its planned length. A stopwatch that ran while the computer slept or Life was closed asks how much of it to keep. A round over midnight belongs to the day it began.

With a length in the plan, `for 1h30m`, Focus and the details of the task show how much is done: "50 min of 1 h 30 min, 2 rounds to go".

The statistics show a day, a week, a month or a year: the total and the period before, the time per day, the hours you focus most, the time by task, list and tag, and every record. `v` changes the period, `h` `l` go to the one before and after, `S` changes the split, a click on a day opens it. `a` adds a record, `i` corrects it, `dd` drops it. `focus 45m Write the report` adds one from anywhere, and `focus 9:00-9:45 Write the report @yesterday` one with its time.

`S` in the Calendar can show the time in focus as a thin line beside the day, and the Review counts the hours of the week.

## The small month in the Journal

Each day shows what waits there: `○` event, `•` task, `▲` payment or goal deadline, `×` done. Click a day to open it, click it again to add something, drag a task onto a day to move it. Point at a day to read what is planned.

| Key | What it does |
| --- | --- |
| `Tab` | Goes to the month and back to the lists |
| `h` `j` `k` `l` | Day and week, when the month is chosen |
| `[` `]` | Previous and next month |
| `gd` | Goes to a day you type |
| `m` | Moves the selected task: choose a day, `Enter`. `e` moves every one of a repeating task |
| `v` | Opens the day in the Calendar |
| `t` | Today, when the month is chosen |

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
life show tasks ~work
life show tasks "Work this week"
life find anna call
life show board ~work
life show matrix
life show timeline 2027-01
life show calendar mon..fri
life show focus "last week"
life add "coffee 4 usd #food"
life due --notify
life remind
life ledger > life.journal
life guide
```

`life show tasks` prints the tasks of one list: `today`, `tomorrow`, `next`, `inbox`, `all`, `done`, `~work`, `#calls` or the name of a filter. `life find` looks for words in everything and prints each match with its kind and ref. `life show board ~work by priority` prints the columns of a board, `life show matrix` the four fields with their rules, and `life show timeline` the tasks from their first to their last day, for the days you name. `life show calendar` prints some days with their things, how long they take and the free time between 7:00 and 21:00: `2026-12-28..2027-01-03`, `mon..fri`, `tomorrow`, `next` or `2027-01`. `life show focus` prints the focused time of `today`, `week`, `month`, `year` or `"last week"` by list, tag and task. `life due --notify` sends a desktop notification only when something is due: a bill, a deadline, the weekly review, a tape measurement or old account balances. `life remind` waits for reminders and sends each one on time; `life remind --once` sends what is due now and ends. `life ledger` exports the money as an hledger journal. `life guide` prints the instructions for an LLM assistant, and `life apply` lets it write many changes at once, all or nothing.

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

Something of several days is one record with `day` and `last_day`. `minutes` says how long something takes on its day; without it nothing is invented in the data.

A repeating task or event is one record with a rule in plain words, such as `"repeat": "every 3 days"`, and `day` is its next date. One of its dates gets a record of its own, `k3f9a2xq/2026-12-27`, only when it was finished, skipped or changed, so two devices that finish the same date write the same record. `order` keeps the place of a task or a list that was moved by hand. It is a short text that sorts between the two neighbours, so moving one task changes one record. Without it a task stands where it was added.

Finished focus time is a `focus` record: `day`, `minutes`, the `time` it began, the `entry` or `habit` it was for, and `round` when it was a whole round of the timer. Its name is made of the moment it began and the device, so two windows or a crash never save the same round twice, and two devices never mix theirs up. The lengths are `setting` records: `focus-round`, `focus-break`, `focus-long-break`, `focus-rounds` and `focus-next`.

A changed field of the matrix is a `matrix` record, such as `"place": "important", "priorities": ["high"], "date": "later than 7 days"`. What it leaves out follows the usual rule, and all devices share it.

A filter is a `filter` record, such as `"title": "Work this week", "lists": ["work"], "dates": ["late", "next 7 days"]`. A task fits when it fits every part, and a part that is left out does not matter. All devices share your filters.

The view of each list, how it is grouped, sorted and folded, what the Calendar shows, which smart lists stand beside your tasks and what you opened lately from the search window, is kept on this computer in `~/.local/state/life/views.json`. Which reminders were already shown is kept on this computer in `~/.local/state/life/reminders.json`, and what the timer runs now in `~/.local/state/life/focus.json`. All three are outside the data.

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

The phone is for adding and checking quickly: Today, Calendar, Money, Health and Library, with the same one-line quick add as the terminal. It installs on Android 9 or newer and is tested on Android 10 and 17. It has no internet permission, so its data stays on the phone until sync exists. The data uses the same `events/<device>/<year-month>.jsonl` files.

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
