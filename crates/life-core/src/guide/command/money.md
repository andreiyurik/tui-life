## Money

- `life show money` prints this month: in and out, where it went, budgets, accounts, next payments and the last entries. `life show money 2026-11`, `life show money food`, an account as in `life show money savings`, `life show money transfer` and `life show money food 2026-11` narrow it.
- Read money only when the question is about it. Every change of money waits for the person.

## Import a bank statement

1. Read the file and `life show money`, then match the statement to an account.
2. Skip lines that are already in `life list transaction`: same day, amount and account.
3. Give each line a category the person already uses. Ask about the ones you can't place.
4. Send all lines through one `life apply --llm`, then set the final balance with `life add --llm "balance <account> <amount>"`.

```json
{"do":"set","kind":"transaction","fields":{"type":"expense","text":"Groceries","amount":"41.20","currency":"USD","day":"2026-12-27","category":"food","account":"bank"}}
```
