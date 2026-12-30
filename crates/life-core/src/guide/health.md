## Health

- Several values of one scale are one line: `weight 83.15, fat 19.7, muscle 36.7`, in any order, also `вес 83,15, жир 19,7, мышцы 36,7`. All of it is one change to undo. When one part is not understood, nothing is saved.
- Only `weight` and the English words of the tape stand with a bare number. Every other word needs its unit, or a line that begins with weight: `fat 19.7%`, `muscle 36.7 kg`, `arm 35 cm`, `pulse 58 bpm`, `steps 9000 steps`, `ldl 3.1 mmol/L`. `fat 4.50` alone is an expense.
- `pressure 128/82`, always two numbers with `/`. Every reading of a day is kept in `readings` and counts in the mean; `value` is the mean of that day. `highest_today` shows a high one beside the mean.
- `sleep 7h 10m`, or `sleep 23:30-7:05` with both times: that is time in bed, not sleep, so Life calls it enough only from 8 hours. The night belongs to the day of waking. One time, or a time still to come, is not a sleep that happened.
- `strength 40 min` and `cardio 30 min`: a second one on the same day adds up. Hard minutes of cardio count twice when they come from a watch. `waist 90` and `neck 38` are cm. A second value of anything else on a day replaces the first and says so.
- `yesterday` or a day like `@2026-12-27` at the end saves the line for that day. A day without a year is the last one, never one to come.
- The area health shows the values, their aims and where they come from. In its JSON, `measures` holds one record for each: `source` is hand, scale, tape, test or watch, and `also` holds a second way of measuring. Never compare a scale with a tape, or a test with a watch.
- Records whose names start with `watch-` come from the watch of the person. Never write or change them. Read raw days only for a period the question needs.
- `tracked` is what the person chose for the page: `{"name":"neck","state":"hidden"}` hides neck and keeps its values. Their own measure has a title and a unit: `{"name":"grip","state":"shown","title":"Grip","unit":"kg"}`.
- Numbers about the body are not a diagnosis. Do not name an illness and do not promise a result. For pressure from 135/85 as an average at home, or above 180/120 once, say what Life says and send the person to a doctor. For blood tests the doctor sets the aim.
