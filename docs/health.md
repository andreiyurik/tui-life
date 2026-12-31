# Health

The measures that matter, the tape, a scale, a Garmin watch. [All guides](README.md)

The figure is the same for everybody and stands on a scale. In front stand the four things that say most about how long and how well one lives: endurance, waist, strength and sleep. Under the scale stand pressure, weight and body fat, beside the legs what a blood test or a watch adds. The right side tells where you are, the aim, one next step, the way so far and why it matters. `S` turns the figure to the shape of the body: neck, chest, arm, hips and thigh are for looks and training.

You choose what to follow. The first setup asks it with ticks, `O` adds a measure later, also one of your own such as `grip 48 kg`, and `z` hides one. A hidden measure keeps its values.

A line is as long as what remains to the target, and the wall is the target. Without a target the lines begin at the lowest value. "Lowest" is the lowest of all your values. When there are more values than rows, the latest are all shown, and above a gap stand the last ones of each week, month, quarter or year. The last line says which. A target counts from the value you had when you set it.

| Key or click | What it does |
| --- | --- |
| `h` `j` `k` `l` | Move between the labels. `l` from the right side goes into the history |
| `Space`, `Enter`, a second click, "+ add" | Opens a field in the label. `Enter` saves, `Tab` saves and goes to the next place, `Esc` leaves |
| `o`, "measure all" | Asks the places of the tape one after another. An empty `Enter` skips one, `Shift+Tab` goes back |
| `S` | The shape of the body, and back |
| `O`, "+ add" at the bottom | Adds a measure to follow, or shows a hidden one again |
| `z` | Hides the chosen measure |
| `T`, a click on the target | Sets the target. An empty field takes it away |
| `r` | Fetches from Garmin now |
| `i` `dd` | Correct the last value in its label, drop the last value. A day with several readings goes as a whole, and Life says how many |
| `Tab`, a click on a day | Goes into the history: `j` `k` choose a day, `Space` or `i` corrects it in its row, `dd` drops it, `h` goes back |

The numbers of a scale go in one line with `a`, in any order and as one change to undo: `weight 83.15, fat 19.7, muscle 36.7`, or `вес 83,15, жир 19,7, мышцы 36,7`. When one part is not understood, nothing is saved. On this page every word of the body takes a bare number: `fat 19.7`, `sleep 7`, `strength 40`, `steps 9000`. Elsewhere only `weight` and the English words of the tape do, because `fat 4.50` may be butter: type the unit there, like `fat 19.7%`, `sleep 7h`, `strength 40 min`, `arm 35 cm`, or take the offer with `Tab`. `pressure 124/79` and `sleep 23:30-7:05` work everywhere.

A day keeps every pressure you type, and all of them count in the mean of 7 days. Strength and brisk minutes of a day add up. A second weight or sleep replaces the first, and Life says so. Two times tell how long you were in bed, not how long you slept, so Life calls that enough only from 8 hours. A bedtime counts as even when it moves by 30 minutes or less and no night was over an hour off. A very high pressure stays in sight with what to do until a later one is lower or the day is over. `@12-08` is the last 8 December, never one to come.

The page opens on the first of sleep, endurance, strength and waist that needs something. What got better stands first on the right, and an aim you reached is green. The first setup has one line for a measure of your own, like `grip 48 kg`. On the page `O` adds one, and finds older measures that have values but are not on the page.

The tape is asked for every 2 weeks, by the oldest place you still measure, so the waist alone does not silence the rest. A place that you left out for 4 weeks while you measured others is not asked for again.

A number that is hard to believe, such as a weight of 806 kg, is not saved anywhere: not in the field, not with `a`, not with `life add`. `a` begins with the chosen measure.

Body fat is worked out from the tape when Life knows your height and sex. It asks for them where the body fat stands. A scale and a tape measure in different ways, so Life never draws them as one line.

Life is not a doctor and names no illness. It says when a home average of pressure should be shown to one, and what to do when a single reading is very high.

### A Garmin watch

Life can read sleep, VO2max, pulse, HRV, steps, brisk minutes and strength training from Garmin Connect, over Garmin's own API for personal use. It only reads. You make the key yourself, it is not your password:

1. On the Health page choose "Connect Garmin" and press `Enter`, then `Enter` again: the page of Garmin opens in your browser.
2. There press Create Key, read the terms, choose how long the key works, and create it. Garmin shows it only once.
3. Paste it into Life, choose the same length and press `Enter`.

The key lies in the password storage of this computer, not in `~/life`, and does not go to your other devices; the numbers do. The first time Life fetches a year, the newest days first. If it is interrupted, it goes on next time. Later it fetches when it opens, if the numbers are older than an hour, when you open Health, if they are older than 6 hours, and with `r`. It reads the last 14 days again each time, because nights and activities are corrected later. Nothing runs while Life is closed.

A value you type stands for its day, and the value of the watch stays beside it. `u` never takes back what came from the watch. When Garmin does not answer, the page says from which day the numbers are. A week before the key ends Life tells you. `Enter` on Garmin offers a new key or to disconnect: that forgets the key and keeps your numbers. `life garmin check` prints the names and types of the fields Garmin sends, without a value.
