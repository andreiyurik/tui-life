## Repeats and reminders

- Something that repeats is one entry with `repeat`, and its `day` is the next date: `life set --llm entry <ref> repeat="every 2 weeks on fri"`. `state=done` finishes only this time and moves it on. One date has the ref with the day, like `<ref>/2026-12-30`: `day=2026-12-31` moves only that one, `state=dropped` skips it.
- `life set --llm entry <ref> remind=10m,1d` sets reminders before the start, `remind=09:00` at a clock time that day.
