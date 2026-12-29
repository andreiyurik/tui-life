## Repeats and reminders

- Something that repeats is one entry: `repeat` holds the rule and `day` its next date. Write the rule in words, like `every 3 days`, `every weekday`, `every 2 weeks on fri` for every second Friday, `every month on 5`, `every month on last fri`, and add `after finishing`, `until 2027-06-01` or `for 10 times` when needed.
- `done` on something that repeats finishes only this time, and Life moves it to its next date. The ref with a day at the end is one date of it, like `water-plants/2026-12-30`: set `day` to move only that one, `dropped` to skip it. What you set on the ref without a day counts for every one.
- `remind` is a list like `["on time", "10m", "1d", "09:00"]`: before the start, or a clock time on the day. `snooze` reminds once more at a moment like `2026-12-27T15:30`.
