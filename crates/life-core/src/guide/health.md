## Health

- Several values of one scale are one line: `weight 83.15, fat 19.7, muscle 36.7`, in any order, also `вес 83,15, жир 19,7, мышцы 36,7`. All of it is one change to undo. When one part is not understood, nothing is saved.
- `pressure 128/82`, also `давление 128 на 82`. Two readings in one line are saved as their mean: `pressure 128/82 124/80`. A second pressure on the same day replaces the first.
- `sleep 7h 10m`, `sleep 7`, or `sleep 23:30-7:05` with the times. The night belongs to the day of waking.
- `strength 40` and `cardio 30` are minutes, hard minutes of cardio count twice when they come from a watch. Also `steps 9000`, `pulse 58`, `vo2max 43`, `ldl 3.1`, `hba1c 5.4`, `waist 90`, `neck 38`.
- `yesterday` or a day like `@2026-12-27` at the end saves the line for that day.
- The area health shows the values, their aims and where they come from. In its JSON, `measures` holds one record for each: `source` is hand, scale, tape, test or watch, and `also` holds a second way of measuring. Never compare a scale with a tape, or a test with a watch.
- Records whose names start with `watch-` come from the watch of the person. Never write or change them. Read raw days only for a period the question needs.
- `tracked` is what the person chose for the page: `{"name":"neck","state":"hidden"}` hides neck and keeps its values. Their own measure has a title and a unit: `{"name":"grip","state":"shown","title":"Grip","unit":"kg"}`.
- Numbers about the body are not a diagnosis. Do not name an illness and do not promise a result. For pressure from 135/85 as an average at home, or above 180/120 once, say what Life says and send the person to a doctor. For blood tests the doctor sets the aim.
