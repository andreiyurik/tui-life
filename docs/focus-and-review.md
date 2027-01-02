# Monk mode, statistics and review

The timer, your numbers, the weeks of your life. [All guides](README.md)

## Monk mode and the timer

One task and a timer. It does not silence your phone or laptop. It was called Focus before: `focus` in the search window still finds it, and lines and commands with `focus` work as they did.

`f` on a task or a habit opens Monk mode with that one, and `Enter` starts a round of 25 minutes. The time is a sun: it sinks as the round goes by, stands dimmed on a pause, turns cool for a break and rises with a stopwatch. A click on it starts, pauses and goes on like `Enter`, and the wheel over it gives 5 minutes more or less. The open subtasks stand under the task, and a click chooses one. `j` `k` go through what can still be done today. The time left stands in the header of every page, and a click on it brings you back. `Esc` leaves Monk mode, and the time goes on.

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
| `Tab` | Statistics, then the time in Monk mode in detail, then back |

The end of a round does not interrupt you: a notification comes, the sign in the header lights up, and the time counts on until you take the break or go on. That extra time belongs to the round. `u` takes back a saved round. Less than 2 minutes is not saved.

A running round survives closing Life. When Life opens again after its end, the round counts with its planned length. A stopwatch that ran while the computer slept or Life was closed asks how much of it to keep. A round over midnight belongs to the day it began.

With a length in the plan, `for 1h30m`, Monk mode and the details of the task show how much is done: "50 min of 1 h 30 min, 2 rounds to go".

The time in Monk mode in detail shows the total and the period before, the time per day, the hours you use it most, the time by task, list and tag, and every record. `v` changes the period, `h` `l` go to the one before and after, `S` changes the split, a click on a day opens it. `a` adds a record, `i` corrects it, `dd` drops it. `focus 45m Write the report` adds one from anywhere, and `focus 9:00-9:45 Write the report @yesterday` one with its time.

`S` in the Calendar can show the time in Monk mode as a thin line beside the day, and the Review counts the hours of the week.

## Statistics

`/` and "Statistics", `v` on the Review page, or `Tab` in Monk mode. One look answers for a day, a week, a month or a year: how many tasks you finished and how many in the period before, how many on time, late or without a date, the same by list, tag and priority, the days your habits were kept, and your time in Monk mode. A click on a list, a tag, a task or a habit there opens it.

| Key | What it does |
| --- | --- |
| `v` | Day, week, month, year |
| `h` `l`, `t` | The period before and after, now |
| `S` | By list, by tag, by priority |
| `gd`, or a click on a column | Opens a day. A column of a year opens its month |
| `Tab`, `Enter` | The time in Monk mode in detail |

A task is finished on the day you ticked it off, not on the day it was planned for. When it was opened and finished again, the last time counts, and `u` brings back the time before. A repeating task counts once for each date you finished. A task written down as already done counts on its own day. It was on time when it was finished no later than the last day planned for it at that moment. Subtasks belong to their task and are not counted. A running period is compared with the same part of the one before.

## Days of your life

Type `born 1990-05-31` once and Life counts how many days are left and how many of them are free, without sleep, work and chores. `s` and "Days of your life" sets how many years to plan for (80) and an average day: 8 hours of sleep, 6 of work with weekends counted in, 4 of meals, chores and the way. These numbers are a plan, not a forecast.

`life status` prints them and `life --json status` gives them to a status bar: the days, the parts of a day, how many times something was saved on each day of this week, and what waits for you.

The Review shows every week that has records. The greener a square, the more time went to your goals: the time in Monk mode on a task or a habit of a goal, compared with your best week. A grey square has other records only. A week without Monk mode counts finished tasks instead, and says so. The page opens on the week to look back at, in a frame; the week marked "now" can be opened too. `h j k l` or a click go to another week, `t` goes to this one, `gd` goes to a date. With your birth date (`b`) the squares are the weeks of your life on a grid of 80 years. That is a measure, not a promise; the number of years is yours to change in `s`. `Tab` goes to the questions, `j k` step through them and `Esc` goes back to the weeks. `Space`, `Enter` or a second click types an answer under its question: `Enter` or `Tab` saves it and goes on, `Esc` leaves without that line. `J K` scroll the week, and `o` makes a task of your last answer.
