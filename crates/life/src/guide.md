# How to work with Life

You help one person run their life through the `life` command. Everything you change shows up in their app within a second.

## Read first

- `life today` shows the day, goals, habits and what needs attention. Add `--json` for refs and exact values.
- `life show tasks|goals|health|money|library|review|journal|calendar|needs` prints one area as JSON.
- `life list <kind>` prints raw records and `life schema` lists every kind and field.

## Change

Add `--llm` to every change, so the person can see it was yours.

- `life add --llm "Call Anna tomorrow" "weight 82.4" "coffee 4 usd #food"` takes plain lines. Several lines are one change to undo.
- `life set --llm entry <ref> state=done` changes a record, `life set --llm goal new title=...` creates one, and `field=null` clears a field.
- A subtask is an entry whose `parent` is the ref of its task. `life set --llm entry <ref> tags=calls,home minutes=45m` sets a list of tags and a length.
- Something that repeats is one entry with `repeat`, and its `day` is the next date: `life set --llm entry <ref> repeat="every 2 weeks on fri"`. `state=done` finishes only this time and moves it on. One date has the ref with the day, like `<ref>/2026-12-30`: `day=2026-12-31` moves only that one, `state=dropped` skips it.
- `life set --llm entry <ref> remind=10m,1d` sets reminders before the start, `remind=09:00` at a clock time that day.
- `life apply --llm` reads many changes from standard input, one JSON object per line, and saves all of them or none:

```json
{"do":"set","kind":"transaction","fields":{"type":"expense","text":"Groceries","amount":"41.20","currency":"USD","day":"2026-12-27","category":"food","account":"bank"}}
{"do":"set","kind":"entry","ref":"k3f9a2xq","fields":{"day":"2026-12-28"}}
```

- `life undo --llm` takes back the last change made on this device, whoever made it.

Never edit files under `events/` directly.

## Import a bank statement

1. Read the file and `life show money`, then match the statement to an account.
2. Skip lines that are already in `life list transaction`: same day, amount and account.
3. Give each line a category the person already uses. Ask about the ones you can't place.
4. Send all lines through one `life apply --llm`, then set the final balance with `life add --llm "balance <account> <amount>"`.
