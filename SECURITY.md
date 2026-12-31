# Security

Life keeps health, money and plans, so a hole in it matters.

## Report it privately

Please do not open a public issue. Use [Report a vulnerability](https://github.com/andreiyurik/tui-life/security/advisories/new) on the Security tab. Only the maintainer sees it.

Say what you did, what happened and which commit you used. Use the sample data (`life --demo`), never your own records or keys.

One person maintains Life, so there is no promise of a date. There is no reward. If you like, the fix names you.

Fixes go to the newest version on `master`. Older ones get none.

## What counts

- An assistant saves a big change without your yes, or reads what Life says it never gets
- A device that was not joined, or was forgotten, reads or changes data
- Someone in between reads the exchange of two devices
- Keys land in `~/life`, in a log or in a message
- A file, a sync or an answer of a model makes Life run commands or write outside its folders
- The phone app shows its data to other apps

## What is known and not a hole

- `~/life` is not encrypted. Programs that run as you can read and change it. Encrypt your disk.
- The question before big changes stops mistakes of an assistant. It is no wall against a program that already runs as you.
- What an assistant reads goes to the service you chose.
- A joined device is fully trusted.
- The public relays see internet addresses, times and amounts, but not what you wrote.
