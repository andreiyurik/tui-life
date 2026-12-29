## Saved filters

- A saved filter is a `filter` record, a smart list like "Work this week". Its `ref` is its title in small letters with hyphens, like `work-this-week`. A task must fit every part that is set: `lists` (refs, and `inbox`), `folders` (names), `tags` with `tags_match` `any`, `all` or `none`, `priorities`, `dates` like `["late", "next 7 days"]`, `after 7 days` or `no date`, `words` in the title, `repeats` and `has_length`. Set a part to `null` to take it away. When a list it names is gone, the filter shows nothing: offer to correct it. Renaming a folder also means changing `folders` of its filters in the same call.
- Read one with `show`, area `tasks` and its name as `which`.
