## Tasks and lists

- `life show tasks today|tomorrow|next|inbox|all|done|~list|#tag|<filter>` prints only those tasks, in their groups and in their order. `~list` tells how many of its tasks are done and the newest of them: ask for `"~work done"` or `"~work all"` for the others. A saved filter goes by its name: `life show tasks "Work this week"`. `life list filter` prints them all.
- A subtask is an entry whose `parent` is the ref of its task. `life set --llm entry <ref> tags=calls,home minutes=45m` sets a list of tags and a length.
- `life set --llm entry <ref> list=work section=Website` moves a task, `list=null section=null` puts it in the Inbox. The order by hand is `order`, a short text compared like words: give a task one between the `order` of its new neighbours and leave theirs alone.
- A list has `sections`, `folder`, `color` and `order`. `state=archived` hides it, `life drop list <ref>` puts its tasks in the Inbox. To rename a section, change it in the list and in its tasks with one `life apply`.
- `life show board ~work [by section|date|priority|list|tag]` prints the columns of a board, also the empty ones. `life show timeline [days]` prints tasks from `day` to `last_day` and counts the ones before, after and without a date.
- Something that takes several days, like a trip, has `last_day` beside `day`. It is planned for each of its days and is late only after the last one. When only `day` changes, `last_day` moves with it.
