## Important and urgent

- For "what is important but not urgent?", call `show` with area `matrix`: its fields are `important-urgent`, `important`, `urgent` and `neither`, each with its tasks. Add `which` to look at one list. Tasks that no rule holds stand under "In no field".
- To move a task to another field of the matrix, change its `priority`, or its `day` when it should be more or less urgent. The rule of a field is a `matrix` record whose ref is its place, with `title`, `priorities`, `date` like `within 2 days`, `lists` and `tags`. Change a rule only when the person asks for it; `null` puts a part back to the usual rule.
