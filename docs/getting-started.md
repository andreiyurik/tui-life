# Getting started

The first setup, the pages, the Cockpit and the search over everything. [All guides](README.md)

A control panel for your life in the terminal: a Bullet Journal, goals, habits, health, money and a library, stored as plain text that an LLM can read and change.

## Run

```sh
scripts/fetch-opentui.sh
cargo build --release
target/release/life --demo
```

`life --demo` uses sample data in a temporary folder. `life` alone uses `~/life`, which it creates on the first change. `?` lists every key.

## First setup

An empty Life starts with a few questions: a big goal and a small one, a habit, your body, your birth date, your currency, your accounts, your regular payments and your assistant. `Enter` skips a question, also the one about the assistant: nothing is connected until you choose who answers. `Esc` goes back, and nothing is saved before the last page. One `u` takes the whole setup back. A big goal you name there goes on with its own questions at the end. To answer again, press `s` and choose "First setup".

## Pages

| Key | Page | What it shows |
| --- | --- | --- |
| `1` | Cockpit | A dial of your day with what is left of it, the one thing today, a small dial per area, and what needs you |
| `2` | Tasks | Your lists, their tasks as a list, a Kanban board, a matrix or a timeline, and everything about the selected task |
| `3` | Calendar | Your time in blocks: a day, 3 days, a week, a month, a year, or a list of what comes |
| `4` | Journal | An open notebook: the day on the left page, a small month and what comes later on the right. `v` opens the day in the Calendar |
| `5` | Goals | Your big goals as mountains, and with `v` a path to every small goal: where you are, where today is, the weeks that are left and the next steps. Below it your habits with a month to fill in, and the days that matter |
| `6` | Health | What matters for your health on a figure that stands on a scale: where you are, the aim and one next step for each, by hand or from a Garmin watch |
| `7` | Money | The month as a river: what comes in, where it goes from the biggest to the smallest, what stays. Below it accounts, payments and entries |
| `8` | Library | A bookcase: what you read now stands with its cover to you, what waits and what you finished lies in piles |
| `9` | Review | Your weeks as squares, this week as a light one marked "now", and beside them the time on goals and three questions. The answers are typed in place: `Enter` saves one and goes to the next |
| `0` | Projects | Your projects with their tasks and their files: tables, photos, documents, the newest first |

`f` shows only one task and times the work on it. `a` adds anything: `Call Anna tomorrow`, `weight 82.4`, `coffee 4 usd #food`, `book Dune`. While you type, Life suggests commands, days, accounts, categories, goals and past expenses: `Tab` takes the first one, `Down` and `Up` pick another, and `Tab` on an empty line lists every command. A command typed on the Russian layout by mistake, such as `цушпре 82`, is offered as `weight 82`. `Space` does the main action for the selected line, `i` edits it, `u` undoes the last change. Hotkeys follow the position of the key, so they work the same on a Russian layout.

The line opens in a window over the page, and the rest of the page grows dim. While you type, the row below says what Life understood: `○ task   Wed 13 Jan   15:00`. In the Calendar the window leaves the chosen day or hour in sight. `Enter save`, `Esc close` and `Tab shows more` stand in the border and can be clicked, and so can every suggestion. The border turns green for a moment when it is saved, and yellow when it is not. A click beside the window keeps what you typed. A window smaller than 60x17 shows a plain line at the bottom instead. While a suggestion is chosen the border says `Enter take`; a list that goes on says `↓ 4 more` and the wheel turns it. What `Esc` left unsaved comes back with `Up` on the next empty line.

With [voxtype](https://github.com/peteonrails/voxtype) running you can speak instead. Begin with your own dictation key on any page: the assistant window opens, shows that it listens, for how long and how loud voxtype hears you, and the words land in its line, never on the page as commands. Nothing is sent before you read it and press `Enter`; while voxtype writes, `Enter` is dim and does nothing. In a line that is already open, or in your notes, the words land where the cursor stood. Or press `c`, or `a`, and hold `Space` on the empty line while you speak. Where the terminal does not tell when a key is let go, as inside tmux, press `Space` once to begin and once to end; holding works there too. In a line with text `Space` is a space, and `Ctrl+D` adds more by voice where the cursor stands. Life itself never turns the microphone on in any other way, and it does not hear the sound: voxtype tells only its level, and when it does not, Life shows the seconds alone.

In the assistant window a name that voxtype spelled in another way becomes the one in your Life: "Martha" turns into "Marta" when only Marta is there. It is underlined, and `Tab` brings back what was heard. When `Tab` has another work at that moment, such as `save it as a task`, the key is `Ctrl+T`; the row below the line names it. Only a spelling that sounds the same is changed: `th` and `t`, `ph` and `f`, `c` and `k`, `y` and `i`, `ё` and `е`, a doubled letter or a silent `h`. Any other name that is close stays as heard, and `Tab` takes the one from your Life: after "Миша" the window offers "Маша, from your Life", underlines the word it means, and a second `Tab` brings "Миша" back. Life does both only for a word with a capital letter that is no common word and stands nowhere in your data, when exactly one name fits. Sums, dates, numbers and what stood in the line before you spoke stay as they are.

`Esc` throws the dictation away and leaves your draft and a question that waits for your yes as they are. The keys act again when voxtype has ended, after 2 seconds at most; until then a second `Esc` does nothing. When Life leaves during a recording that you began with `Space`, the recording ends too; one that you began with your dictation key goes on. Spoken sentences in the line of `a` are read like typed ones: `Call Anna tomorrow at ten.` and `Coffee, 4 dollars.` get their day, time and sum, and the row below shows them before `Enter`. Words said over a window without a field are kept in the line of the assistant window: `Ctrl+L` shows them.

Life protects the page only while voxtype says that it listens or writes, and 0.4 seconds longer. When voxtype still has another dictation in its queue, that text may come after you closed the line, and then its letters are keys like any others. So with several dictations in a row, wait for the last words before you press `Esc` or `Enter`. The same is true for other dictation tools that type: open a line with `c` or `a` first.

A click selects. A second click, or `Enter`, opens the details, and `Esc` comes back to where you were. The side buttons of the mouse go back and forward as in a browser, and so do `Ctrl+o` or `Alt+←` and `Alt+→`: to the page, the day, the list and the line you left. Turning many days or months in a row, by keys, arrows or the wheel, is one step; `t` is a step of its own. With a window open, back closes it, unless something unsaved is typed there: then it stays and says what `Enter` and `Esc` do there, such as `Enter saves, Esc closes`. A new line closes and comes back with `Up`. The buttons work in foot, kitty and Ghostty, also inside tmux; Alacritty does not pass them on, so use the keys there. `Ctrl+i` goes forward where the terminal tells it from `Tab`. Only the box in front of a thing, or `Space`, finishes it, and the line below says so: `Done: Call Anna, u to undo`. Bills are paid and books are moved on with `Space` too, never with a click on their name.

`!` chooses the main task of the day. There is one a day, so the star moves, and one `u` brings it back. On a subtask it chooses the whole task. The keys in the last line, and words such as "Press a to add", are buttons. The wheel scrolls any list with an arrow, and a click on the arrow turns a page of it. What happened is told on the line above the keys, so the keys stay where they are. `?` lists every key, and a click on a line there runs it. In "Needs you" every line names what happens next, and when a line is chosen the button stands above the list.

## The Cockpit

The dial is your day from 6 to 24. What has gone is dark, what is left is lit, events are pieces of it. In the middle stands what is left of today and how much of it is free, and below it the event that is on and the next one, also at night. A click on an event chooses it, a click anywhere else on the dial opens the Calendar.

The ring also shows the light of the day: night, the blue hour, the golden hour and the day, with the sun or the moon where you are now. Events then lie on a thin line inside it. The line below tells the next golden hour and sunset or sunrise. `z`, or a click on that line, opens the light of today: morning and evening, sunrise and sunset, and how long the day is. The golden hour is when the sun stands between 6 degrees above and 4 below the horizon, the blue hour from 4 to 6 below. In the far north or south they may not come on some days, and Life says so. Everything is counted on this computer, without the internet.

The place is a guess from your time zone, so the times say "about". `i` in the opened view, or "Your place" in the settings (`s`), changes it: type a large city, or coordinates such as `48.9 2.4` for any other place. They are kept to about 10 km, only on this computer, and no assistant is told. When the time zone names no place, the dial stays plain, and the line below offers to choose one with `z`.

Beside it stands the one thing today, with its goal, its time and its buttons. They act on it, also when another line is chosen. When nothing is chosen yet, the Cockpit asks "What is the one thing today?" and offers up to three tasks: planned for today or late first, then steps of a goal that is behind. One click chooses, or `j` `k` and `!`. `a` types your own answer, and it becomes the main task. A step planned for a later day shows its date and moves to today when you choose it. `!` on the main task offers others, and it stays the main one until you choose; `Esc` keeps it. On new data the examples under "Start here" open the line with the text filled in, one of them opens the assistant window with a first question, and a goal without a step asks for its first one.

A small dial opens its page, and Habits opens your first habit. Money shows how much of this month's budgets is left, amber when less is left than the month still has, or your net worth when there are no budgets. Tasks name their goal with `→`. Subtasks are inside their task: `Enter` opens it.

`E` closes the day, and so does a click on "close the day" above the list of today. From 18:00, or when nothing is left to do, a larger button offers it. The things that are left come one by one: `Space` done, `>` tomorrow, `m` another day, `dd` drop, or `n` to skip a repeating task once. Then you choose or type the one thing of tomorrow. `Esc` leaves at any time, and `u` takes back every step. When nothing is left, the day stays closed until midnight or until you plan something new for today.

## Find anything

`/` or `Ctrl+K` opens one window over any page. Type a few letters and choose with the arrows:

- **Things**: tasks open and done, subtasks, details, notes, events, lists, sections, folders, filters, tags, goals, habits, countdowns, books, accounts, bills, payments, reviews. `Enter` goes to the thing itself, wherever it is, also when it is folded, done or archived.
- **Commands**: everything that works at this moment, with its key at the right, and every page, view and setting.
- **Files** of your projects, by name. `Enter` shows the file in its project, where `Space` looks closer and `Enter` opens it.
- **Days**: `12 jan`, `tomorrow` or `next friday` opens that day in the Calendar or the Journal. A month and a year narrow the search: `cinema december 2025`.

Words may come in any order and in parts. Typing mistakes are forgiven when nothing fits better, and so is the wrong keyboard layout: `цщкл` finds Work. `Tab` or a right click shows what else you can do with a thing, `Ctrl+D` finishes a task and `Ctrl+T` plans it for today without leaving the window. An empty field shows what you opened lately. `Esc` brings you back to where you were.
