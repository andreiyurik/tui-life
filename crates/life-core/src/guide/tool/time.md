## Time

- For questions about time, call `show` with area `calendar` and `which`: `2026-12-28..2027-01-03`, `mon..fri`, `tomorrow` or `next`. Each day has its things, how long they take, and the free time between them. "When do I have two free hours?" is answered from the line "Free", never by guessing.
- To plan a day, give tasks a `time` and `minutes` inside free time, one call for all of them. Leave some time free, and leave events where they are.
- For "where did my time go?", call `show` with area `focus` and `which`: `today`, `week`, `last week`, `month` or `year`. It has the total, the period before, and the time by list, tag and task. What was planned for a task is its `minutes`.
- For "how was my week?" or "what did I finish?", call `show` with area `statistics` and `which` as for `focus`: tasks finished now and in the time before, on time, late and without a date, by list, tag and priority, the days of each habit, and time in Monk mode.
- Time that was already spent is a `focus` record, shown to the person as Monk mode: `add` the line `focus 45m Write the report`, or create one with `day`, `minutes`, and `time`, `entry` or `habit` when you know them. The timer of Monk mode belongs to the person: you cannot start, pause or stop it. If they ask for that, tell them to press `f` on a task.
