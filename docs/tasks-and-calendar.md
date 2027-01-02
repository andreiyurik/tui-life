# Tasks and calendar

Quick add, lists, filters, Kanban, Matrix, Timeline, repeating, reminders, time blocks. [All guides](README.md)

## Tasks

One line sets everything about a task: `Write the report ~work/website #writing !high for 45m tomorrow`.

| Part | Meaning |
| --- | --- |
| `~work`, `~work/website` | List, and a section in it. A new name makes a new list |
| `#writing` | Tag. The word of a goal, such as `#launch`, links the task to that goal |
| `!high` `!medium` `!low`, or `!1` `!2` `!3` | Priority. A lone `!` at the start makes it the main task of the day |
| `for 45m`, `for 1h30m` | How long it takes |
| `at 15:00`, `at 15:00-16:30` | When you plan to do it. A time at the very start makes an event: `9:30 Dentist`, `9:30-10 Bank` |
| `tomorrow at 10`, `at 9 on friday`, `7 in the evening`, `завтра в 10`, `в 7 вечера` | A bare hour is a time beside a day or with its part of the day. Beside a day `at 1` to `at 6` is the afternoon, 7 to 23 is as written. Hours from one to twelve may be words: `tomorrow at ten`, `завтра в десять`. In `Meet at 7 Eleven` and `Read chapter 10 tomorrow` the number stays in the title. The line under the field shows the time before you save |
| `@fri`, `@01-15`, `@2027-03`, `@someday` | Day, month or no date |
| `friday`, `on friday`, `next friday`, `next week`, `day after tomorrow`, `15 jan`, `in 3 days`, `завтра`, `в пятницу` | The day in words, at the end of the line. The line under the field shows it. It may also stand first: `Tomorrow call Anna`, `В пятницу сдать отчёт`, and a bare `Friday` with a time, as in `Friday at 15:00 dentist`. A bare hour behind a first day is a time before a comma, a part of the day or a thing to do: `Tomorrow at 10, dentist`, `Завтра в 10 позвонить маме`. In `Завтра в 2 раза больше` it stays in the title. In the middle, as in `Plan friday with Anna`, or in `Monday blues playlist`, it stays in the title. `next week` is its Monday, and `sat`, `sun` and `wed` alone need `on` or a time |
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
| `S` | Chooses what is shown: lists, finished things, payments, deadlines, countdowns, time in Monk mode |

`a` adds at the chosen day and time, and the row under the typed text says so. What you type wins: `15:00 Call Anna @fri` goes to Friday. `Space`, `m`, `M`, `p`, `#`, `!`, `>`, `n`, `i`, `e` and `dd` work as on the Tasks page. `J J J` is one change, so one `u` takes it back. When something repeats, Life asks whether to move only this one or every one.

"To plan" lists the tasks without a day and those left from earlier. Drag one onto a time or a day, or choose it and press `Enter`: it goes to the chosen time, and the next one goes right after it. Drag a block back there to take its day away. In a small window the list takes the place of the hours until you choose a task.
