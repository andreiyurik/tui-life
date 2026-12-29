## Tasks and lists

- To move a task, set its `day`. To finish it, set `state` to `done`; `dropped` means it won't be done. A subtask is an entry whose `parent` is the ref of its task.
- To read one list, call `show` with area `tasks` and `which`: `today`, `next`, `inbox`, `~work`, `#calls` or the name of a saved filter. Tasks come in the order the person sees. A list tells how many tasks are done and the newest of them: ask for `~work done` or `~work all` for the others.
- `list` and `section` say where a task is, no list is the Inbox. The order by hand is `order`, a short text compared like words: to put a task between two others, set only its own `order` to a text between theirs. Lists have `folder`, `color`, `sections` and `order` too.
- To rename a section, change `sections` of the list and `section` of its tasks in one call. A list that is no longer needed gets the state `archived`; when you drop a list, its tasks go to the Inbox.
- `show` with area `board` and `which` like `~work` or `~work by priority` gives the columns the person sees on the board, and area `timeline` with days like `2027-01` gives tasks from their first to their last day.
- `last_day` is for something that takes several days, like a trip from `day` to `last_day`. When only `day` changes, `last_day` moves with it. It does not go together with `repeat`.
