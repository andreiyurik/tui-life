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

A click selects. A second click, or `Enter`, opens the details, and `Esc` comes back to where you were. The side buttons of the mouse go back and forward as in a browser, and so do `Ctrl+o` or `Alt+←` and `Alt+→`: to the page, the day, the list and the line you left. Turning many days or months in a row, by keys, arrows or the wheel, is one step; `t` is a step of its own. With a window open, back closes it, unless something unsaved is typed there: then it stays and says what `Enter` and `Esc` do there, such as `Enter saves, Esc closes`. A new line closes and comes back with `Up`. The buttons work in foot, kitty and Ghostty, also inside tmux; Alacritty does not pass them on, so use the keys there. `Ctrl+i` goes forward where the terminal tells it from `Tab`. Only the box in front of a thing, or `Space`, finishes it, and the line below says so: `Done: Call Anna, u to undo`. Bills are paid and books are moved on with `Space` too, never with a click on their name.

`!` chooses the main task of the day. There is one a day, so the star moves, and one `u` brings it back. On a subtask it chooses the whole task. The keys in the last line, and words such as "Press a to add", are buttons. The wheel scrolls any list with an arrow, and a click on the arrow turns a page of it. What happened is told on the line above the keys, so the keys stay where they are. `?` lists every key, and a click on a line there runs it. In "Needs you" every line names what happens next, and when a line is chosen the button stands above the list.

Money needs no currency when it is clear: `coffee 4.50`, or `coffee 4` when you paid for coffee before, is an expense in your usual currency. So is a line with a number and a day that has passed, `lunch 12 yesterday` or `обед 12 вчера`, and one that begins with `-12`, `spent 12` or `потратил 12`. Food goes to your food or eating-out budget when you have one; without a category the line says "no category". `Read 20 pages` and `Buy 2 lamps tomorrow` stay tasks. With a currency the number may come first: `50 usd food`. On the Money page `lunch 12` is one too. A line with a time, `!`, a day, a repeat, a list or a goal is a plan, so without a currency it stays a task or an event. Today and past days can still be an expense: `coffee 4.50 today`, `taxi 12.30 @27-12`. `salary 500 usd` is income, because it starts with the word. The line under the field says what it will be before you press `Enter`. A value that is not a number, such as `neck 6j`, is not saved: it stays in the field with the reason. `life add` saves the other lines and names the one it left out.

On the Money page income flows in green into one bar, and from there every category leaves in its own color, the biggest on top. A block is as high as its sum. What stays is green and the last. A category keeps its color in every month. `▲ over` marks a category over its budget. A month that spends more than it earns takes the rest "From savings", drawn in grey. A click on a stream, `j k`, or the mouse wheel over the river lights the way of a category and shows its budget, its entries and where they were paid, the biggest first. `Esc` shows all again. A click on an income selects its newest entry. `[ ]` go to another month, drawn with the budgets you have now, and `t` comes back; accounts, net worth and payments are always those of today. When there is no room for every category, the smallest stand together under "17 more": a click, or going down to them, opens them. `y` shows the whole year without budgets, and `[ ]` then go to another year. Money in a currency without a rate is told beside the river, not counted in it: a click asks for the rate. "130 USD left without an entry" is what your new balances show as gone, but no entry explains. `w` shows your net worth over the last 12 months. `weight 180 lb` is saved in the unit of the weights you already have.

## The Cockpit

The dial is your day from 6 to 24. What has gone is dark, what is left is lit, events are pieces of it. In the middle stands what is left of today and how much of it is free, and below it the event that is on and the next one, also at night. A click on an event chooses it, a click anywhere else on the dial opens the Calendar.

The ring also shows the light of the day: night, the blue hour, the golden hour and the day, with the sun or the moon where you are now. Events then lie on a thin line inside it. The line below tells the next golden hour and sunset or sunrise. `z`, or a click on that line, opens the light of today: morning and evening, sunrise and sunset, and how long the day is. The golden hour is when the sun stands between 6 degrees above and 4 below the horizon, the blue hour from 4 to 6 below. In the far north or south they may not come on some days, and Life says so. Everything is counted on this computer, without the internet.

The place is a guess from your time zone, so the times say "about". `i` in the opened view, or "Your place" in the settings (`s`), changes it: type a large city, or coordinates such as `48.9 2.4` for any other place. They are kept to about 10 km, only on this computer, and no assistant is told. When the time zone names no place, the dial stays plain, and the line below offers to choose one with `z`.

Beside it stands the one thing today, with its goal, its time and its buttons. They act on it, also when another line is chosen. When nothing is chosen yet, the Cockpit asks "What is the one thing today?" and offers up to three tasks: planned for today or late first, then steps of a goal that is behind. One click chooses, or `j` `k` and `!`. `a` types your own answer, and it becomes the main task. A step planned for a later day shows its date and moves to today when you choose it. `!` on the main task offers others, and it stays the main one until you choose; `Esc` keeps it. On new data the examples under "Start here" open the line with the text filled in, and a goal without a step asks for its first one.

A small dial opens its page, and Habits opens your first habit. Money shows how much of this month's budgets is left, amber when less is left than the month still has, or your net worth when there are no budgets. Tasks name their goal with `→`. Subtasks are inside their task: `Enter` opens it.

`E` closes the day, and so does a click on "close the day" above the list of today. From 18:00, or when nothing is left to do, a larger button offers it. The things that are left come one by one: `Space` done, `>` tomorrow, `m` another day, `dd` drop, or `n` to skip a repeating task once. Then you choose or type the one thing of tomorrow. `Esc` leaves at any time, and `u` takes back every step. When nothing is left, the day stays closed until midnight or until you plan something new for today.

## Find anything

`/` or `Ctrl+K` opens one window over any page. Type a few letters and choose with the arrows:

- **Things**: tasks open and done, subtasks, details, notes, events, lists, sections, folders, filters, tags, goals, habits, countdowns, books, accounts, bills, payments, reviews. `Enter` goes to the thing itself, wherever it is, also when it is folded, done or archived.
- **Commands**: everything that works at this moment, with its key at the right, and every page, view and setting.
- **Files** of your projects, by name. `Enter` shows the file in its project, where `Space` looks closer and `Enter` opens it.
- **Days**: `12 jan`, `tomorrow` or `next friday` opens that day in the Calendar or the Journal. A month and a year narrow the search: `cinema december 2025`.

Words may come in any order and in parts. Typing mistakes are forgiven when nothing fits better, and so is the wrong keyboard layout: `цщкл` finds Work. `Tab` or a right click shows what else you can do with a thing, `Ctrl+D` finishes a task and `Ctrl+T` plans it for today without leaving the window. An empty field shows what you opened lately. `Esc` brings you back to where you were.

## Tasks

One line sets everything about a task: `Write the report ~work/website #writing !high for 45m tomorrow`.

| Part | Meaning |
| --- | --- |
| `~work`, `~work/website` | List, and a section in it. A new name makes a new list |
| `#writing` | Tag. The word of a goal, such as `#launch`, links the task to that goal |
| `!high` `!medium` `!low`, or `!1` `!2` `!3` | Priority. A lone `!` at the start makes it the main task of the day |
| `for 45m`, `for 1h30m` | How long it takes |
| `at 15:00`, `at 15:00-16:30` | When you plan to do it. A time at the very start makes an event: `9:30 Dentist`, `9:30-10 Bank` |
| `@fri`, `@01-15`, `@2027-03`, `@someday` | Day, month or no date |
| `friday`, `on friday`, `next friday`, `next week`, `day after tomorrow`, `15 jan`, `in 3 days`, `завтра`, `в пятницу` | The day in words, at the end of the line. The line under the field shows it. In the middle, as in `Plan friday with Anna`, it stays in the title. `next week` is its Monday, and `sat`, `sun` and `wed` alone need `on` or a time |
| `@mon..fri`, `@01-05..01-09` | The first and the last day of something longer |

`A` adds subtasks to the selected task, one after another, until `Esc`. Finishing a task finishes its subtasks, and the message says how many were open. `e` shows every field, with details of several lines. `list Work: To do, Waiting` makes a list with sections. Tasks without a date wait under "Later" in the Journal; `t` brings one to today.

## The Tasks page

The left column has Today, Tomorrow, Next 7 days, Inbox, All and Done, then your filters, your lists in their folders and your tags. The middle column has the tasks of the chosen one, the right column has everything about the selected task. `h` `l`, `Tab` and a click move between them. `Enter` goes in, `Esc` goes back. A window narrower than 118 columns shows two of the three, and one narrower than 86 shows one.

`a` adds to what is chosen: to the list and the section of the selected task, to today, or with the tag. The row under the typed text says where it goes. Paste several lines to add several tasks at once.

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

`m` opens a small calendar. Type a day there with the words of the add line, `sat`, `5 jan`, `завтра`, or choose it with the arrows, `h j k l` or a click. What Life does not understand it says, and nothing moves.

In a form a click chooses the field. Category shows the ones you have while you type: `Tab` or a click takes one.

`Space`, `m`, `t`, `>`, `n`, `!`, `A`, `e` and `dd` work as on the other pages. `M`, `p` and `#` work there too, and `gl` opens a task from another page in its list.

In the right column `Enter` changes the selected line in place and `dd` takes it away. In the details `Enter` starts a new line, and `Esc` or a click elsewhere saves. When the text changed on another device meanwhile, both versions are kept.

`→` beside a task means that it leads to a goal, with its name when there is room. In the details a click on the goal, or `gl`, opens it, and "change" chooses another one.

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

## Kanban, Matrix and Timeline

List, Kanban, Matrix and Timeline stand at the top right of the Tasks page. `v` goes to the next one, a click opens any of them. Every list remembers its own view, and the selected task stays selected. All four show the same tasks, so the usual keys work everywhere, `Enter` opens the details, and one `u` takes back any move.

### Kanban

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

## Projects and their files

A project is a list of tasks with folders and files attached to it, so the Kanban board, the calendar and the timer work for it as they are. `0` opens a desk. At the top lie the folders of your projects in the colors of their lists, below them the things of the chosen one as sheets, the one changed last first: a folder, a table, a document, a photo. A yellow note holds what is left to do and, below, the goals these tasks lead to. A click on a goal opens it.

Under the note stands what is selected, with its full name. A photo, table or text is seen there without opening it, when there is room: `xlsx`, `xls`, `ods` and `csv` as a table, photos in full color where the terminal can show them (foot, kitty, Ghostty, WezTerm), and notes as text.

The piles at the right, such as Tables, Photos and Documents, hold the files of every project together, by month, the newest first. When there are more than three kinds, the two largest keep their piles and the rest lie together in Other files.

`Plan.xlsx`, `Plan v2.xlsx` and `Plan copy 2026-12-10.xlsx` in one folder are versions of one file. Only the one changed last is shown, with another sheet behind it. A click on that sheet or `z` lays the older ones beside it. In a very small window the desk is a plain list.

Files stay where they are. Life keeps only the path, and never moves, changes or deletes a file.

| Key | What it does |
| --- | --- |
| `+` | Attaches a folder or a file. Type a part of its name, or a path such as `~/Doc`; `Tab` goes into a folder. `Enter` attaches, a second `Enter` takes it off, and the window stays for the next one until `Esc` |
| `h` `j` `k` `l` | The folder, file or task beside, below or above |
| `Tab` | From the folders to the files, then to the note |
| `Enter` | Goes into the project, opens a file in its program, opens a folder in the file manager, opens a task or a goal. A second click does the same |
| `Space` | Looks closer at a file over the whole page. There `j` and `k` go to the next file, `J` and `K` scroll, `h` and `l` move through the columns of a table, and `Space` or `Esc` closes it |
| `z` | Shows or hides the older versions of a file |
| `Esc` | Back to the folder of the project |
| `y` | Opens the folder of what is selected in the file manager |
| `o` | Opens the note of the project in Obsidian, or your vault when the project has no note |
| `S` | Chooses the file manager |
| `gl` | Opens the list of the project on the Tasks page |
| `a`, or a click on "a adds a task" | Adds a task to the chosen project. `+ New project` on the desk adds a project |
| `i`, `p`, `dd` | Renames a project, gives it a color, archives or deletes it. On an attached folder or file `dd` takes it off, and the files stay. A goal is dropped on Goals |

`project Blog ~/Documents/blog` in the line makes a project with its folder at once, and does the same for a list you already have. A project may have several folders and single files.

The file manager is the one your system uses for folders, until you choose another with `S` or in the settings (`s`). A manager that runs in the terminal, such as tfm, Yazi, ranger, nnn or lf, takes the place of Life until you close it. The choice belongs to this computer, and the attached paths to your data: a folder that is not on this computer is shown as missing.

The page reads the names, sizes and dates of the files when you open it and when you come back to the window. Hidden files, `node_modules`, `target` and similar folders are left out.

### Kanban of projects

`v`, or a click on Kanban at the top right, shows every project as a card in one of four columns: Idea, Active, Waiting, Done. Life remembers which of the two you use.

A card says what to do next, when, how much is done, the focused time of this week and the goal it leads to. A project without a next step says so, and so does one that nobody touched for a week. A waiting project says what or whom it waits for and when to ask again. On that day it also stands under Needs you in the Cockpit.

| Key | What it does |
| --- | --- |
| `>` `<` | Moves the project to the next stage or the one before. `<` on an idea takes it off the board, back to Other lists, and nothing is lost. `u` takes it back |
| `D` | Finished: straight to Done. It says how many tasks stay open |
| `w`, or a drag | Carries it to any column: `h` `l` choose, `Enter` puts it there, `Esc` leaves it |
| `h` `j` `k` `l` | The card beside, below or above |
| `Tab` | From the cards to the other lists and back |
| `Enter` | Its tasks. A second click does the same |
| `Space` | Everything about it on one page, the facts an LLM reads too. `J` and `K` scroll, `j` and `k` go to another project |
| `a`, or `+` beside a column | Adds a step to the project, or a project to the column |
| `f` | Starts to focus on its next step |
| `m`, or a click on the date | Another day to ask again |
| `e` | Its stage, what it is for, what it waits for |
| `z` | Shows and hides older finished projects |

A decision or a fact worth keeping is one line: press `a` on the chosen project and type `decision: One page first` or `fact: Olga makes the photos`. From any other page name the project, or a section of it, as in `decision: One page first ~website/texts`. A name that is not there is not saved: the window says which one is the nearest. Without the colon the line is an ordinary task. `Space` shows them on the page of the project, and the Journal keeps the day.

Waiting asks one question: `photos from Olga 8 jan`. Without a day Life asks again in a week.

A list with files stands under Active when it has tasks and under Idea when it has none, until you move it. A plain list such as Groceries stays in the line Other lists below, and `>` puts it on the board. In a small window one column is shown, and the names of the others with their counts stand above it. An amber count means that something there is late or quiet.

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

`remind` in the line sets one or several: `Call Olga at 15:00 remind 10m`, `Pay the tax @fri remind 1d, 9:00`. A reminder is a length before the start (`10m`, `2h`, `1d`), `on time`, or a clock time on that day (`9:00`) or a day before (`1d 18:00`). `♪` marks the row. Habits take clock times, and days that matter take the same words as tasks.

While Life is open, a small window shows the reminder as soon as you are not typing, no form is open and the mouse has been still for a moment. The side button closes it like `Esc`, but not in its first second, so you do not lose one you have not read. Until then it waits as one line at the bottom.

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
| Click an empty time, then click it again | Chooses it, then adds a task there. With `event` before it, as in `event Dentist`, it is an event |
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
| `S` | Chooses what is shown: lists, finished things, payments, deadlines, countdowns, focus time |

`a` adds at the chosen day and time, and the row under the typed text says so. What you type wins: `15:00 Call Anna @fri` goes to Friday. `Space`, `m`, `M`, `p`, `#`, `!`, `>`, `n`, `i`, `e` and `dd` work as on the Tasks page. `J J J` is one change, so one `u` takes it back. When something repeats, Life asks whether to move only this one or every one.

"To plan" lists the tasks without a day and those left from earlier. Drag one onto a time or a day, or choose it and press `Enter`: it goes to the chosen time, and the next one goes right after it. Drag a block back there to take its day away. In a small window the list takes the place of the hours until you choose a task.

## Big goals

A big goal is what the smaller ones are for: buy a house, ride across a country, live from your own work. It takes years, so it has no pace to keep and is never late. Each one is a mountain on the Goals page. The colored part is how far you are, the climber is you. When nothing moved for two weeks, the climber rests in a tent and the page says since when.

Press `O`, or type `big goal Buy a house 60000 usd by 2031` on any page. How far it is comes from the accounts you choose, from a number you type, or from milestones.

`O` asks six short questions, and the mountain grows with every answer: what, by when, done when, why, what is in the way, and the first step. Only the name is needed. `Enter` goes on, also past an empty question, `Shift+Tab` goes back and `Ctrl+S` saves at once. What the name already says is not asked again. `Esc` closes and keeps your words for the next time, also after a restart: the page then says "Go on with" and the name, and `X` clears them. A goal started with `b` on a project remembers that project. `u` takes back the goal, its list and its first step together.

The name chooses the sign on the top. `Down` while you type the name, a click on the sign, or `Enter` on "Sign on the top" in `i` shows all 30.

- "Done when?" decides about the number: `5000 km`, `60000 usd`, or plain words for no number. `i` adds, changes or removes it at any time.
- Every goal has a number of its own. `Space` on the page gives it to this goal. When a typed `km 700` fits several goals, Life asks which.
- A day can be `2031`, `Sep 2028`, `summer 2029`, `end of 2030`, `Q3 2027` or `in 3 years`. If Life does not understand a day, it says so and keeps what you typed.

"Big goals" and "Small goals and habits" at the top of the page show where you are. A click or `v` turns to the other side.

| Key | What it does |
| --- | --- |
| `h` `l`, the wheel | The goal beside |
| `j`, `Enter` | Into the goal: milestones, next steps, projects. `Esc` goes back up |
| `Space` | A new number, or a milestone done |
| `o` | The next step, always a task, whatever its first word. It goes to the project that leads there, or makes a list |
| `A` | Milestones, several with commas |
| `b` | Which projects, lists and small goals lead there. A new name makes a new project. On Projects, Tasks and a small goal `b` chooses the big goal |
| `w` | Lets it wait until the next quarter, or brings it back |
| `D` | Reached. After the last milestone Life asks "is this the top?", because there may be one more |
| `z` | The peaks you reached. `Enter` shows the day again. "Take up a big goal again" in `/` brings back one you let go |
| `gx` | Opens its link, or adds one |
| `J` `K`, `i`, `dd` | Order, edit, let it go |
| `v` | Your small goals, habits and days that matter |

Three to five in front are enough: with more, Life asks once whether one could wait. The Cockpit names the big goal of your main task, and the Review shows the time each one got and asks about two that stand still: `O` or `Tab` goes there, `o` adds a step, `w` lets it wait, `dd` lets it go.

A project or a big goal keeps up to 3 links, such as a channel or a sheet: choose it and paste the address. `gx` or a click opens it. Life never asks the internet about them, and an assistant sees only the name and the site, not the full address.

"Calm motion" in `/` turns animations off on this computer.

## Small goals

`v` on the Goals page shows them. The chosen goal is a path to its flag. The mark is you, the post is today, and a dot is a week. When the weeks do not fit, the dots are months with their names. When the post is ahead of you, the way between you and it is dim. The line below says when you arrive at this pace. Green is on time, amber is more than 3 days after the day you chose.

`goal Spanish 0..500 words @06-01` adds a goal from any page. When the day is missing, `Enter` opens the form with what you typed.

Under it stand the next steps, the tasks linked to the goal, and the lists they live in:

| Key | What it does |
| --- | --- |
| `l`, `h` | Into the next steps, and back to the goal |
| `o` | Adds the next step. It has no day until you give it one |
| `Space`, `t`, `!` on a step | Done, today, the main task today |
| `gl` | The list of the step, or of the goal. `Esc` comes back |
| `Space` on a goal, or a click on your mark | A new value. When the target is there, it calls the goal reached |
| `b` | The big goal it leads to |
| `z` | Shows the goals you reached, with their dates. `Space` opens one again |

A click on Why, Plan or the date edits the goal, a click on Project opens the list.

## Habits

`habit Read` is done or not done on a day. An amount makes it countable: the day is done when the amount is reached.

| Line | What it makes |
| --- | --- |
| `habit Water 8 glasses, after waking up` | 8 glasses every day, with a cue |
| `habit Read 20 pages 5x` | 20 pages on 5 days of the week |
| `habit Stretch 10 min, in the morning` | 10 minutes, under Morning. `in the afternoon` and `in the evening` too |
| `habit Water 2000 ml by 250` | One press adds 250 ml |
| `habit Water 8 glasses remind 9:00 and 15:00` | Reminders at those times. Without this word a habit never reminds you |
| `did Water 3`, `did Read 12 pages yesterday`, `did Train` | Writes down what you did |

One press adds the usual portion: 1 for a small count such as 8 glasses, and the whole amount for minutes and for more than 12 of something. The field "One press adds" in `e` changes it. `■` is a done day, `▪` a day done in part. The days of the week count only when they are done, and the strength counts a part as a part.

| Key | What it does |
| --- | --- |
| `Space`, or a click on the box | Adds one portion. What is done with one press is taken back by the next |
| `+` `-` | One more, one less |
| `X` | Fills the whole day |
| `Enter`, a click on the amount, or a second click on the title | Takes an amount: `3` adds, `-1` takes back, `=6` sets the day, `all` fills it |
| `J` `K`, or dragging | Order by hand, also into another part of the day |
| `dd` | Pauses, archives or removes. Paused and archived habits keep their history and wait under "at rest" |

On the Goals page `l` or `Tab` goes into the month of the habit: `h` `j` `k` `l` choose a day, `[` `]` a month, `gd` goes to a day you type, and the keys above change the chosen day. A click chooses a day, a second click fills it in. Days to come cannot be filled.

When a habit is counted in minutes or hours, the focus time spent on it counts by itself. A reminder stays quiet when the day is done already.

## Days that matter

A countdown is a day to look forward to, or to count from:

| Line | What it shows |
| --- | --- |
| `countdown Trip to Lisbon @05-12` | Trip to Lisbon in 40 days |
| `birthday Anna 1996-04-03`, `birthday Lea 02-29` | Anna turns 31 in 12 days, Lea's birthday tomorrow. The year may be left out |
| `anniversary Together 2021-10-20` | Together, 6 years in 12 days |
| `since Quit smoking 2026-02-20` | Quit smoking 312 days |
| `countdown Payday @01-25 every month` | The next one of a day that comes back |

They stand under your habits on the Goals page, the nearest first. The Cockpit shows them in one line at the bottom, each when it wants to be seen: always, only on its day, or some days before, 7 for a birthday. `e` changes that, and `!` pins one: it is always there, before the others. On its day it stands in the Calendar and in the Journal too, and `S` in the Calendar hides them. `remind 1d 18:00` in the line reminds you. `dd` archives or removes.

29 February is celebrated on the 28th in a year without it. A day that has passed leaves the Cockpit by itself and stays on the Goals page until you archive it.

## Focus and the timer

`f` on a task or a habit opens Focus with that one, and `Enter` starts a round of 25 minutes. The time is a sun: it sinks as the round goes by, stands dimmed on a pause, turns cool for a break and rises with a stopwatch. A click on it starts, pauses and goes on like `Enter`, and the wheel over it gives 5 minutes more or less. The open subtasks stand under the task, and a click chooses one. `j` `k` go through what can still be done today. The time left stands in the header of every page, and a click on it brings you back. `Esc` leaves Focus, and the time goes on.

| Key | What it does |
| --- | --- |
| `Enter` | Starts, pauses and goes on. At the end of a round it takes the break, at the end of a break it starts the next round |
| `Space` | Finishes the task and saves the time so far. The next task is only offered: `Enter` starts it, a second `Space` does nothing. `u` brings back the task and its round |
| `+` `-` | 5 minutes more or less, for this round |
| `0` | Stops and saves the time |
| `b` `n` | Takes a break now, skips the break |
| `f` | Another task or habit, or none. The time is split between them |
| `v` | Rounds, or a stopwatch that counts up |
| `s` | Lengths of rounds and breaks, the rounds before the long break, and whether the next one starts by itself. A plain number is minutes |
| `Tab` | Statistics, then the focus time in detail, then back |

The end of a round does not interrupt you: a notification comes, the sign in the header lights up, and the time counts on until you take the break or go on. That extra time belongs to the round. `u` takes back a saved round. Less than 2 minutes is not saved.

A running round survives closing Life. When Life opens again after its end, the round counts with its planned length. A stopwatch that ran while the computer slept or Life was closed asks how much of it to keep. A round over midnight belongs to the day it began.

With a length in the plan, `for 1h30m`, Focus and the details of the task show how much is done: "50 min of 1 h 30 min, 2 rounds to go".

The focus time in detail shows the total and the period before, the time per day, the hours you focus most, the time by task, list and tag, and every record. `v` changes the period, `h` `l` go to the one before and after, `S` changes the split, a click on a day opens it. `a` adds a record, `i` corrects it, `dd` drops it. `focus 45m Write the report` adds one from anywhere, and `focus 9:00-9:45 Write the report @yesterday` one with its time.

`S` in the Calendar can show the time in focus as a thin line beside the day, and the Review counts the hours of the week.

The Review shows every week that has records. The greener a square, the more time went to your goals: the time in Focus on a task or a habit of a goal, compared with your best week. A grey square has other records only. A week without Focus counts finished tasks instead, and says so. The page opens on the week to look back at, in a frame; the week marked "now" can be opened too. `h j k l` or a click go to another week, `t` goes to this one, `gd` goes to a date. With your birth date (`b`) the squares are the weeks of your life on a grid of 80 years. That is a measure, not a promise; the number of years is yours to change in `s`. `Tab` goes to the questions, `j k` step through them and `Esc` goes back to the weeks. `Space`, `Enter` or a second click types an answer under its question: `Enter` or `Tab` saves it and goes on, `Esc` leaves without that line. `J K` scroll the week, and `o` makes a task of your last answer.

## Statistics

`/` and "Statistics", `v` on the Review page, or `Tab` in Focus. One look answers for a day, a week, a month or a year: how many tasks you finished and how many in the period before, how many on time, late or without a date, the same by list, tag and priority, the days your habits were kept, and your focus time. A click on a list, a tag, a task or a habit there opens it.

| Key | What it does |
| --- | --- |
| `v` | Day, week, month, year |
| `h` `l`, `t` | The period before and after, now |
| `S` | By list, by tag, by priority |
| `gd`, or a click on a column | Opens a day. A column of a year opens its month |
| `Tab`, `Enter` | The focus time in detail |

A task is finished on the day you ticked it off, not on the day it was planned for. When it was opened and finished again, the last time counts, and `u` brings back the time before. A repeating task counts once for each date you finished. A task written down as already done counts on its own day. It was on time when it was finished no later than the last day planned for it at that moment. Subtasks belong to their task and are not counted. A running period is compared with the same part of the one before.

## The Health page

The figure is the same for everybody and stands on a scale. In front stand the four things that say most about how long and how well one lives: endurance, waist, strength and sleep. Under the scale stand pressure, weight and body fat, beside the legs what a blood test or a watch adds. The right side tells where you are, the aim, one next step, the way so far and why it matters. `S` turns the figure to the shape of the body: neck, chest, arm, hips and thigh are for looks and training.

You choose what to follow. The first setup asks it with ticks, `O` adds a measure later, also one of your own such as `grip 48 kg`, and `z` hides one. A hidden measure keeps its values.

A line is as long as what remains to the target, and the wall is the target. Without a target the lines begin at the lowest value. "Lowest" is the lowest of all your values. When there are more values than rows, the latest are all shown, and above a gap stand the last ones of each week, month, quarter or year. The last line says which. A target counts from the value you had when you set it.

| Key or click | What it does |
| --- | --- |
| `h` `j` `k` `l` | Move between the labels. `l` from the right side goes into the history |
| `Space`, `Enter`, a second click, "+ add" | Opens a field in the label. `Enter` saves, `Tab` saves and goes to the next place, `Esc` leaves |
| `o`, "measure all" | Asks the places of the tape one after another. An empty `Enter` skips one, `Shift+Tab` goes back |
| `S` | The shape of the body, and back |
| `O`, "+ add" at the bottom | Adds a measure to follow, or shows a hidden one again |
| `z` | Hides the chosen measure |
| `T`, a click on the target | Sets the target. An empty field takes it away |
| `r` | Fetches from Garmin now |
| `i` `dd` | Correct the last value in its label, drop the last value. A day with several readings goes as a whole, and Life says how many |
| `Tab`, a click on a day | Goes into the history: `j` `k` choose a day, `Space` or `i` corrects it in its row, `dd` drops it, `h` goes back |

The numbers of a scale go in one line with `a`, in any order and as one change to undo: `weight 83.15, fat 19.7, muscle 36.7`, or `вес 83,15, жир 19,7, мышцы 36,7`. When one part is not understood, nothing is saved. On this page every word of the body takes a bare number: `fat 19.7`, `sleep 7`, `strength 40`, `steps 9000`. Elsewhere only `weight` and the English words of the tape do, because `fat 4.50` may be butter: type the unit there, like `fat 19.7%`, `sleep 7h`, `strength 40 min`, `arm 35 cm`, or take the offer with `Tab`. `pressure 124/79` and `sleep 23:30-7:05` work everywhere.

A day keeps every pressure you type, and all of them count in the mean of 7 days. Strength and brisk minutes of a day add up. A second weight or sleep replaces the first, and Life says so. Two times tell how long you were in bed, not how long you slept, so Life calls that enough only from 8 hours. A bedtime counts as even when it moves by 30 minutes or less and no night was over an hour off. A very high pressure stays in sight with what to do until a later one is lower or the day is over. `@12-08` is the last 8 December, never one to come.

The page opens on the first of sleep, endurance, strength and waist that needs something. What got better stands first on the right, and an aim you reached is green. The first setup has one line for a measure of your own, like `grip 48 kg`. On the page `O` adds one, and finds older measures that have values but are not on the page.

The tape is asked for every 2 weeks, by the oldest place you still measure, so the waist alone does not silence the rest. A place that you left out for 4 weeks while you measured others is not asked for again.

A number that is hard to believe, such as a weight of 806 kg, is not saved anywhere: not in the field, not with `a`, not with `life add`. `a` begins with the chosen measure.

Body fat is worked out from the tape when Life knows your height and sex. It asks for them where the body fat stands. A scale and a tape measure in different ways, so Life never draws them as one line.

Life is not a doctor and names no illness. It says when a home average of pressure should be shown to one, and what to do when a single reading is very high.

### A Garmin watch

Life can read sleep, VO2max, pulse, HRV, steps, brisk minutes and strength training from Garmin Connect, over Garmin's own API for personal use. It only reads. You make the key yourself, it is not your password:

1. On the Health page choose "Connect Garmin" and press `Enter`, then `Enter` again: the page of Garmin opens in your browser.
2. There press Create Key, read the terms, choose how long the key works, and create it. Garmin shows it only once.
3. Paste it into Life, choose the same length and press `Enter`.

The key lies in the password storage of this computer, not in `~/life`, and does not go to your other devices; the numbers do. The first time Life fetches a year, the newest days first. If it is interrupted, it goes on next time. Later it fetches when it opens, if the numbers are older than an hour, when you open Health, if they are older than 6 hours, and with `r`. It reads the last 14 days again each time, because nights and activities are corrected later. Nothing runs while Life is closed.

A value you type stands for its day, and the value of the watch stays beside it. `u` never takes back what came from the watch. When Garmin does not answer, the page says from which day the numbers are. A week before the key ends Life tells you. `Enter` on Garmin offers a new key or to disconnect: that forgets the key and keeps your numbers. `life garmin check` prints the names and types of the fields Garmin sends, without a value.

## The Library page

Books, films and articles stand on shelves: books to read, films to watch, finished. When they all fit, every one stands with its cover to you. When there are more, only what you read or watch now stands, with a ribbon, and the rest lies in piles, one line for each. Articles share the shelf of the films, and get their own in a tall window. The color of a cover comes from its title, so it is always the same.

| Key | What it does |
| --- | --- |
| `h` `j` `k` `l` | The thing beside, below, above, also on the next shelf and in a hidden pile |
| `Tab` | The next shelf |
| `Space` | Starts it, then finishes it and asks for one thing to remember. The line below says which |
| `<` | One step back: from finished to now, from now to want |
| `r`, then `1` to `5` | That many stars. `r` alone gives five, and one star less each time |
| `w` | Writes why you want it, or for a finished one what to remember |
| `Enter` or `i` | Edits every field, from the title on |
| `o` | Adds to this shelf: `book ` or `film ` is already typed. `a` always starts with `book `. Another word typed after it wins: `film Stalker by Tarkovsky`. A bare link becomes an article. With a list, a marked day, a priority or a tag the line is a task: `Film the first video ~channel` |
| `gx` | Opens its link |

| Mouse | What it does |
| --- | --- |
| Click | Selects |
| Second click | Edits every field |
| Want, Now, Finished | Puts it there |
| A star, "Why", "Remember", the link | Gives that rating or takes it away again, types the text in place, opens the link |
| `+ add book`, `+ add film`, an empty shelf | Adds one |
| `3 more ›`, `‹ 12`, or the wheel over a shelf | Shows the other piles |
| `Finished 20 ↓` in a small window | Shows the shelf that does not fit |

## The Journal

The left page is the day: its entries, what is left from earlier and your habits. The right page has the small month and Later: the nearest first, with the number of the rest. The number at the bottom is the day of the year. A click on an empty line adds something to this day, and `h` `l` turn the days. A day that has passed shows your habits too: `Space` or a click on the square ticks one you forgot. What is left from earlier can be dragged onto the entries to plan it for today. The red ribbon marks today: it hangs lower on every other day, and a click on it, or `Esc`, brings you back.

A small window shows one page with the week in its head and the habits in a line at the bottom, until you scroll to them. The rest follows below the entries: scroll, or click `Later ↓`.

### The small month

Each day shows what waits there: `○` event, `•` task, `▲` payment or goal deadline, `◆` a day that matters, `×` done. Click a day to open it, click it again to add something, drag a task onto a day to move it. Point at a day to read what is planned.

| Key | What it does |
| --- | --- |
| `Tab` | Goes to the month, which gets a frame, and back to the lists |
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

- Small things are saved at once and shown in the chat: tasks, notes, measurements, books, an amount of a habit, a new countdown, moving or finishing a task. `u` on the page undoes them.
- Money, goals, big goals, links, a changed habit, deletions, rewritten text and any reminder for a habit wait for you: `Enter` saves, `Esc` refuses, and a typed answer such as `it was 13.50` asks for a better version.
- The agent has only Life's own tools. It cannot run commands, open files or browse. Of a project it sees the attached paths, not the files in them.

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

### Assistants outside Life

Claude Desktop, Claude Code and other apps can work with your days too:

```sh
life mcp --setup
```

prints what to copy into each app and changes nothing itself. The app gets the same tools as the assistant in Life, and nothing else of your computer from Life. An assistant that runs commands can use `life` itself: tell it to begin with `life context` and `life guide`, and to put `--llm` into every command that changes something.

- Small things are saved at once, as in the chat.
- Money, goals, deletions and the other big changes wait for you. The Cockpit says so first under "Needs you", every page shows `1 change waits ga` in the last line, and `life due` tells it too. Life never opens the question by itself.
- `ga` opens it: what would change, in plain words and made from your data of this moment. Text of the change stands behind a bar `│`; what stands outside the bar is said by Life. The name of the app is what the app calls itself.

| Key | What it does |
| --- | --- |
| `Enter` | Saves exactly what the window shows, and one `u` takes it back. It works once the question has been open for a moment, and a held key answers one question only |
| `r` | Refuses. A line opens for a reason such as `it was 13.50`; `Enter` refuses with or without words, `Esc` goes back. `u` right after it takes the refusal back |
| `l` | Goes to the next question |
| `Esc` | Later: the window closes and all keep waiting. A click beside the window and the back button do the same |
| `j` `k` | Scroll a long one |

If the change is another one by the time you press `Enter`, nothing is saved and the window shows it anew. Two equal requests are two questions, unless the app only sent the same one again.

A question waits 7 days on the computer where it was asked. `life waiting` lists what waits and tells what became of it, but only Life itself can say yes. An assistant can undo only its own small changes while they are the last one, never yours, never those of another assistant and never one you approved. A question that still waits it can take back.

What the app reads goes to the company behind its model. The general account, `life context`, leaves money and health out and says so; they are told when they are asked for by name. `life find` names what it found there without the sums. This goes by the kind of a record: a task called "Pay back Marta 200" is a task. Other programs that run as you can write to `~/life` without Life, so all this stops mistakes, not an attacker.

## Days of your life

Type `born 1990-05-31` once and Life counts how many days are left and how many of them are free, without sleep, work and chores. `s` and "Days of your life" sets how many years to plan for (80) and an average day: 8 hours of sleep, 6 of work with weekends counted in, 4 of meals, chores and the way. These numbers are a plan, not a forecast.

`life status` prints them and `life --json status` gives them to a status bar: the days, the parts of a day, how many times something was saved on each day of this week, and what waits for you.

## Several devices

Every device keeps all your data and works alone. When two of them meet, each one gives the other the lines it does not have yet. No change is ever lost by this.

```sh
life devices add
```

shows a code. It works once, for 10 minutes, and only while this window is open. On the phone, open **Laptop** in the menu and scan it. On another computer type `life devices join <code>`. From then on both have the data of both.

Whoever has the code while it works, even as a photo, can join. A joined device can read and write everything, also in the name of your other devices, so join only your own. The laptop says at once who joined and how to forget them. When the code no longer works, a photo of it still shows the network addresses and the public key of this laptop: enough to knock, not to get in.

A phone has one laptop. When it joins another one, it leaves the first.

| Command | What it does |
| --- | --- |
| `life devices` | The devices you share with, and when each was last in sync |
| `life devices forget <name>` | Takes the name the device joined with, also when it now calls itself otherwise. Ends the connection at once, also in the middle of a sync. The device gets and gives nothing more until it joins with a new code. What it already has stays on it |
| `life sync --once` | Meets every known device now |
| `life sync` | Stays, answers the others and passes on each change a few seconds after you make it |

To keep it running all the time:

```sh
mkdir -p ~/.config/systemd/user
life sync --service > ~/.config/systemd/user/life-sync.service
systemctl --user daemon-reload
systemctl --user enable --now life-sync.service
```

The phone syncs when you open the app, a moment after each change and about once an hour in the background, and only while `life sync` runs on the laptop. While the laptop is away, the phone shows how many changes wait. A long first sync goes in small parts and goes on where it was cut. If one of the two has an older Life, it keeps the lines it cannot read yet and says so; a Life so old that it cannot keep them is told as another version, and the changes go on waiting.

Both devices have to be on at the same time. They find each other on the home network or over the internet through [iroh](https://www.iroh.computer). The connection is encrypted from device to device, so the public relays that help when there is no direct way cannot read it. They do see the internet addresses of your devices, when they talk and how much. The name service sees the public key of each device and which relay it uses. Both belong to n0, the makers of iroh. The question for a key goes through the name server of your network, or a public one such as Cloudflare when that one fails, so these see the public key too. Life does not ask your router to open a port.

The key of this device and the list of the others are in `~/.local/state/life/sync`, readable only by you, and are never sent to the other devices. They belong to one data folder: with another `LIFE_DIR`, Life refuses to sync, so sample data cannot get into your real data.

## Commands

```sh
life today
life context
life show money
life show tasks ~work
life show tasks "Work this week"
life find anna call
life show board ~work
life show matrix
life show timeline 2027-01
life show calendar mon..fri
life show focus "last week"
life show statistics month
life show big-goals
life show projects
life show project work
life show pricing-page
life show habits
life show countdowns
life status
life add "coffee 4 usd #food"
life due --notify
life remind
life ledger > life.journal
life guide
life waiting
life mcp --setup
```

`life show` prints an area in short: what matters now, with a ref for each thing, and a last line that says what was left out. `all` after the area says much more, up to about four pages. `life show <ref>` tells one record in full; only a very long text or row of subtasks is cut inside, with a count of what is left out. `--json` gives a program every field and leaves nothing out, so a script that reads `life show` needs `--json`. `life context` puts your day, goals, projects and what is stuck on one page for an assistant; `large` says more, and `money` and `health` add those.

`life show tasks` prints the tasks of one list: `today`, `tomorrow`, `next`, `inbox`, `all`, `done`, `~work`, `#calls` or the name of a filter. For a list it counts the finished tasks and prints them only when asked, as in `"~work done"` or `"~work all"`. `life find` looks for words in everything and prints each match with its kind and ref. `life show board ~work by priority` prints the columns of a board, `life show matrix` the four fields with their rules, and `life show timeline` the tasks from their first to their last day, for the days you name. `life show calendar` prints some days with their things, how long they take and the free time between 7:00 and 21:00: `2026-12-28..2027-01-03`, `mon..fri`, `tomorrow`, `next` or `2027-01`. `life show focus` prints the focused time of `today`, `week`, `month`, `year` or `"last week"` by list, tag and task. `life show statistics` prints what the statistics show for the same periods, `life show habits` the amounts of every day, and `life show projects` each project with its stage, its next step, its open tasks and attached paths. `life show project work` prints everything about one project as Markdown for a person or an LLM, and `--json` gives the same facts to a program. `all` after it says more, and the last line counts what is still left out. `life show money` takes a month, a category, an account or `transfer`, as in `"savings 2026-11"`. `life due --notify` sends a desktop notification only when something is due: a bill, a deadline, the weekly review, a tape measurement or old account balances. `life remind` waits for reminders and sends each one on time; `life remind --once` sends what is due now and ends. `life status` counts the days of your life and the free ones among them. `life ledger` exports the money as an hledger journal. `--help` or `-h` after any command only prints the help, and a word such as `--halp` that a command does not know is refused: nothing is saved then. `life guide` prints a short guide for an LLM assistant and the names of its topics, `life guide money` one topic, and `life apply` lets it write many changes at once, all or nothing. With `--llm`, a big change such as money, a goal or a deletion waits for you instead of being saved.

## Parts

- `crates/life-core`: data, validation, undo, quick add, habit strength, money, health and the views of every page
- `crates/life`: the `life` command, for you and for an LLM
- `crates/life-agent`: the connection to agents over the Agent Client Protocol, the built-in agent for APIs and local models, the tools they get and the rules for asking you
- `crates/life-tui`: the OpenTUI interface
- `crates/life-sync`: the code that joins two devices and the exchange between them
- `crates/life-mobile`: the same rules for the phone, through UniFFI
- `android`: the Android app, Kotlin and Jetpack Compose

## Data

Every change is one JSON line in `~/life/events/<device>/<year-month>.jsonl`:

```json
{"id":"2026-12-27T09:12:03.123Z/0/desktop","by":"me","do":"set","kind":"entry","ref":"k3f9a2xq","fields":{"text":"Call Marta"}}
```

Every change has a time, a count for changes of the same moment and the name of its device, and this is its place in the order on all devices. A device takes no line that is more than a day ahead of its own clock, so a year set wrong on one device cannot put a wrong time on later changes everywhere. Such a line stays where it was written and is offered again at every meeting, and both sides say which device to check. The true time of such lines is unknown. The first time Life opens after the clock is right again, it gives them the time of that moment in their old order, says so ("The clock of this phone was about a year ahead. 3 changes from then now count as made today.") and keeps the old lines in a `.ahead` file beside the log. So they win over changes that another device made to the same fields before that moment, and lose to later ones. When Life cannot tell alone whether its clock was ahead or is behind now, because all its lines or those of another device are ahead too, it moves nothing until it meets a device whose clock agrees.

A device writes its own changes only to its own folder, so copying folders between devices never causes a conflict. All devices combine the same events in the same order. When two devices change the same field, the newest change wins and the older one stays in the file.

`life schema` prints every kind and its fields. `life check` finds damaged lines, and `life check --repair` moves them into a file beside the others, such as `2026-12.damaged`, so that the warning goes away. A line that a newer Life wrote is not damaged: it stays in its place, and Life says to update. `LIFE_DIR` changes the data folder and `LIFE_DEVICE` the device name.

Something of several days is one record with `day` and `last_day`. `minutes` says how long something takes on its day; without it nothing is invented in the data.

A repeating task or event is one record with a rule in plain words, such as `"repeat": "every 3 days"`, and `day` is its next date. One of its dates gets a record of its own, `k3f9a2xq/2026-12-27`, only when it was finished, skipped or changed, so two devices that finish the same date write the same record. `order` keeps the place of a task or a list that was moved by hand. It is a short text that sorts between the two neighbours, so moving one task changes one record. Without it a task stands where it was added.

Finished focus time is a `focus` record: `day`, `minutes`, the `time` it began, the `entry` or `habit` it was for, and `round` when it was a whole round of the timer. Its name is made of the moment it began and the device, so two windows or a crash never save the same round twice, and two devices never mix theirs up. The lengths are `setting` records: `focus-round`, `focus-break`, `focus-long-break`, `focus-rounds` and `focus-next`.

A habit with an amount has `amount`, `unit` and `portion`. Each press is a `portion` record of its own, such as `"habit": "k3f9a2xq", "day": "2026-12-27", "amount": 1, "of": 8`, and a day is the sum of its portions. Two devices that add to the same day offline lose nothing, one `u` takes back one press, and `of` keeps what was asked for when you change the habit later. A `check` record, `<habit>/<day>`, means the whole day. Focus time is added when the page is read and not stored twice.

A countdown is a `countdown` record: `day`, or `02-29` without a year, `type` (`day`, `birthday`, `anniversary`, `since`), `show` and `pinned`. When a task was finished is not stored: it is read from the event that changed its `state` to `done`.

A changed field of the matrix is a `matrix` record, such as `"place": "important", "priorities": ["high"], "date": "later than 7 days"`. What it leaves out follows the usual rule, and all devices share it.

An attached folder or file is an `attachment` record with its `list` and `path`. A path in your home folder starts with `~`, so it fits another computer with the same folders.

A filter is a `filter` record, such as `"title": "Work this week", "lists": ["work"], "dates": ["late", "next 7 days"]`. A task fits when it fits every part, and a part that is left out does not matter. All devices share your filters.

The view of each list, how it is grouped, sorted and folded, what the Calendar shows, which smart lists stand beside your tasks, the file manager and what you opened lately from the search window, is kept on this computer in `~/.local/state/life/views.json`. Which reminders were already shown is kept on this computer in `~/.local/state/life/reminders.json`, what the timer runs now in `~/.local/state/life/focus.json`, and the place you chose for the light of the day in `~/.local/state/life/place.json`. All four are outside the data, so they are not synced.

### Copy and restore

Everything you wrote is in one folder, so a copy of `~/life` is a whole backup. Each copy gets a name with the date and time, and the last line checks it:

```sh
copy=~/life-copy-$(date +%Y-%m-%d-%H%M%S) &&
cp -aT ~/life/ "$copy" &&
LIFE_DIR="$copy" life check
```

To go back to a copy, first close Life everywhere: every window, `life sync` if it runs, and the reminders with `systemctl --user stop life-remind.service`. Then write the name of your copy in the first line and run the whole block. It puts the present folder aside under a name with the date and time, where it stays until you delete it yourself. When a step fails, the next ones do not run:

```sh
copy=~/life-copy-2026-12-28-193000 &&
ls "$copy/events" &&
folder=$(realpath ~/life) &&
mv -vT "$folder" "$folder-before-$(date +%Y-%m-%d-%H%M%S)" &&
cp -aT "$copy" "$folder" &&
life check
```

When `~/life` is gone completely, there is nothing to put aside, so run only the `cp` line, with the name of your copy: `cp -aT ~/life-copy-2026-12-28-193000 ~/life`.

The block also works when `~/life` is a link to a folder in another place. Then open Life again and start the reminders with `systemctl --user start life-remind.service`.

An open Life says that its folder is gone, and shows the restored data a moment after it is back. When something can't be saved, the line you typed stays open and the reason stands below it.

## Test

```sh
cargo test --workspace
cargo test -p life-core --test areas -- --ignored
cargo test --release -p life-core --test statistics -- --ignored --nocapture
cargo clippy --workspace --all-targets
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

## Android

The phone shows what matters now and takes one line at a time. It has two places and a **Write** button that is always in reach:

- **Today**: the time left in the day with the light of the sun, the golden hour, the next event, the one thing to do, habits, money left and weight.
- **Goals**: every big goal as a mountain with its sign and its next step. A new goal takes four short questions.

Days, Money and Health open with one tap from Today. Books and films, the look back at the week, the city for sun times, the daily reminder, the laptop and undo are in the menu. Every tap that changes your data can be undone.

It installs on Android 9 or newer and is tested on Android 17. Your data stays on the phone until you join a laptop, and then goes only to that laptop. The camera is used only while you scan the code, and sample data is never synced. The data uses the same `events/<device>/<year-month>.jsonl` files, and data from older versions of the app opens unchanged.

You need Java 21, the Android SDK with `platforms;android-37.2` and `ndk;28.2.13676358`, and two Rust targets:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
echo "sdk.dir=$HOME/Android/Sdk" > android/local.properties
cd android
./gradlew :app:assembleRelease
adb install -r app/build/outputs/apk/release/app-release.apk
```

The release APK is for 64-bit ARM phones and is signed with this computer's debug key. An update has to be signed with the same key, or Android asks you to uninstall the app first, which deletes its data. So before you keep real data on the phone, sign with a key of your own. Keep the key and a file like this one outside the repository, or the build refuses them:

```
storeFile=life.jks
storePassword=...
keyAlias=life
keyPassword=...
```

and build with `./gradlew :app:assembleRelease -Plife.signing=/full/path/life-signing.properties`, or set `LIFE_SIGNING` to that path.

To test, start an emulator. The device tests delete the app's data, so do not run them on the phone you use:

```sh
cargo test -p life-mobile
android/gradlew -p android :app:testDebugUnitTest :app:lintDebug
ANDROID_SERIAL=emulator-5554 scripts/test-on-device
```

`scripts/test-on-device` runs all device tests and, while they run, a sample laptop for them to talk to. Without it the tests of the sync fail. The sample laptop holds only sample data and takes orders only from this computer and its emulators, but its `life sync` is a real one: it listens on every network of this computer and uses the servers of iroh. At the end, also after Ctrl+C or `kill`, the script stops what it started, but not the emulator.

`cargo test -p life-sync --test far -- --ignored` joins two sample devices directly and over a relay of iroh. It needs the internet.
