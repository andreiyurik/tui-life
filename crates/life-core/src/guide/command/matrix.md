## Important and urgent

- `life show matrix [today|inbox|all|~list|#tag|<filter>]` sorts open tasks into four fields: `important-urgent`, `important`, `urgent` and `neither`. "What is important but not urgent?" is the field `important`. What no rule holds stands under "In no field".
- A field of the matrix is a `matrix` record whose ref is its place: `life set --llm matrix important date="later than 7 days" priorities=high,medium place=important`. It has `title`, `priorities` (high, medium, low, none, top), `date` (`within 2 days`, `later than 2 days` or `any`), `lists` and `tags`. `null` puts one part back to the usual rule. Change a rule only when the person asks. To move a task to another field, change its `priority` or its `day`.
