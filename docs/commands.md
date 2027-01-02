# Commands

The life command for you, for scripts and for an LLM. [All guides](README.md)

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
life backup
life restore
life export
life guide
life waiting
life mcp --setup
```

`life show` prints an area in short: what matters now, with a ref for each thing, and a last line that says what was left out. `all` after the area says much more, up to about four pages. `life show <ref>` tells one record in full; only a very long text or row of subtasks is cut inside, with a count of what is left out. `--json` gives a program every field and leaves nothing out, so a script that reads `life show` needs `--json`. `life context` puts your day, goals, projects and what is stuck on one page for an assistant; `large` says more, and `money` and `health` add those.

`life show tasks` prints the tasks of one list: `today`, `tomorrow`, `next`, `inbox`, `all`, `done`, `~work`, `#calls` or the name of a filter. For a list it counts the finished tasks and prints them only when asked, as in `"~work done"` or `"~work all"`. `life find` looks for words in everything and prints each match with its kind and ref. `life show board ~work by priority` prints the columns of a board, `life show matrix` the four fields with their rules, and `life show timeline` the tasks from their first to their last day, for the days you name. `life show calendar` prints some days with their things, how long they take and the free time between 7:00 and 21:00: `2026-12-28..2027-01-03`, `mon..fri`, `tomorrow`, `next` or `2027-01`. `life show focus` prints the time in Monk mode of `today`, `week`, `month`, `year` or `"last week"` by list, tag and task. `life show statistics` prints what the statistics show for the same periods, `life show habits` the amounts of every day, and `life show projects` each project with its stage, its next step, its open tasks and attached paths. `life show project work` prints everything about one project as Markdown for a person or an LLM, and `--json` gives the same facts to a program. `all` after it says more, and the last line counts what is still left out. `life show money` takes a month, a category, an account or `transfer`, as in `"savings 2026-11"`. `life due --notify` sends a desktop notification only when something is due: a bill, a deadline, the weekly review, a tape measurement or old account balances. `life remind` waits for reminders and sends each one on time; `life remind --once` sends what is due now and ends. `life status` counts the days of your life and the free ones among them. `life ledger` exports the money as an hledger journal. `life backup` makes a checked copy of all your data, `life restore` goes back to one after your yes, and `life export` writes everything as Markdown: [more about these three](data-and-backup.md#copy-and-restore). `--help` or `-h` after any command only prints the help, and a word such as `--halp` that a command does not know is refused: nothing is saved then. `life guide` prints a short guide for an LLM assistant and the names of its topics, `life guide money` one topic, and `life apply` lets it write many changes at once, all or nothing. With `--llm`, a big change such as money, a goal or a deletion waits for you instead of being saved.
