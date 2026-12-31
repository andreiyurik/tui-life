# Data and backup

The format of the log, copies, restoring. [All guides](README.md)

Every change is one JSON line in `~/life/events/<device>/<year-month>.jsonl`:

```json
{"id":"2026-12-27T09:12:03.123Z/0/desktop","by":"me","do":"set","kind":"entry","ref":"k3f9a2xq","fields":{"text":"Call Marta"}}
```

Every change has a time, a count for changes of the same moment and the name of its device, and this is its place in the order on all devices. A device takes no line that is more than a day ahead of its own clock, so a year set wrong on one device cannot put a wrong time on later changes everywhere. Such a line stays where it was written and is offered again at every meeting, and both sides say which device to check. The true time of such lines is unknown. The first time Life opens after the clock is right again, it gives them the time of that moment in their old order, says so ("The clock of this phone was about a year ahead. 3 changes from then now count as made today.") and keeps the old lines in a `.ahead` file beside the log. So they win over changes that another device made to the same fields before that moment, and lose to later ones. When Life cannot tell alone whether its clock was ahead or is behind now, because all its lines or those of another device are ahead too, it moves nothing until it meets a device whose clock agrees.

A device writes its own changes only to its own folder, so copying folders between devices never causes a conflict. All devices combine the same events in the same order. When two devices change the same field, the newest change wins and the older one stays in the file.

`life schema` prints every kind and its fields. `life check` finds damaged lines, and `life check --repair` moves them into a file beside the others, such as `2026-12.damaged`, so that the warning goes away. A line that a newer Life wrote is not damaged: it stays in its place, and Life says to update. `LIFE_DIR` changes the data folder and `LIFE_DEVICE` the device name.

Something of several days is one record with `day` and `last_day`. `minutes` says how long something takes on its day; without it nothing is invented in the data.

A repeating task or event is one record with a rule in plain words, such as `"repeat": "every 3 days"`, and `day` is its next date. One of its dates gets a record of its own, `k3f9a2xq/2026-12-27`, only when it was finished, skipped or changed, so two devices that finish the same date write the same record. `order` keeps the place of a task or a list that was moved by hand. It is a short text that sorts between the two neighbours, so moving one task changes one record. Without it a task stands where it was added.

Finished focus time is a `focus` record: `day`, `minutes`, the `time` it began, the `entry` or `habit` it was for, and `round` when it was a whole round of the timer. Its name is made of the moment it began and the device, so two windows or a crash never save the same round twice, and two devices never mix theirs up. The lengths are `setting` records: `focus-round`, `focus-break`, `focus-long-break`, `focus-rounds` and `focus-next`.

A habit with an amount has `amount`, `unit` and `portion`. Each press is a `portion` record of its own, such as `"habit": "k3f9a2xq", "day": "2026-12-27", "amount": 1, "of": 8`, and a day is the sum of its portions. Two devices that add to the same day offline lose nothing, one `u` takes back one press, and `of` keeps what was asked for when you change the habit later. A `check` record, `<habit>/<day>`, means the whole day. Focus time is added when the page is read and not stored twice.

A countdown is a `countdown` record: `day`, or `02-29` without a year, `type` (`day`, `birthday`, `anniversary`, `since`), `show` and `pinned`. When a task was finished is not stored: it is read from the event that changed its `state` to `done`.

A changed field of the matrix is a `matrix` record, such as `"place": "important", "priorities": ["high"], "date": "later than 7 days"`. What it leaves out follows the usual rule, and all devices share it.

An attached folder or file is an `attachment` record with its `list` and `path`. A path in your home folder starts with `~`, so it fits another computer with the same folders.

A filter is a `filter` record, such as `"title": "Work this week", "lists": ["work"], "dates": ["late", "next 7 days"]`. A task fits when it fits every part, and a part that is left out does not matter. All devices share your filters.

The view of each list, how it is grouped, sorted and folded, what the Calendar shows, which smart lists stand beside your tasks, the file manager and what you opened lately from the search window, is kept on this computer in `~/.local/state/life/views.json`. Which reminders were already shown is kept on this computer in `~/.local/state/life/reminders.json`, what the timer runs now in `~/.local/state/life/focus.json`, and the place you chose for the light of the day in `~/.local/state/life/place.json`. All four are outside the data, so they are not synced.

### Copy and restore

Everything you wrote is in one folder, so a copy of `~/life` is a whole backup. Each copy gets a name with the date and time, and the last line checks it:

```sh
copy=~/life-copy-$(date +%Y-%m-%d-%H%M%S) &&
cp -aT ~/life/ "$copy" &&
LIFE_DIR="$copy" life check
```

To go back to a copy, first close Life everywhere: every window, `life sync` if it runs, and the reminders with `systemctl --user stop life-remind.service`. Then write the name of your copy in the first line and run the whole block. It puts the present folder aside under a name with the date and time, where it stays until you delete it yourself. When a step fails, the next ones do not run:

```sh
copy=~/life-copy-2026-12-28-193000 &&
ls "$copy/events" &&
folder=$(realpath ~/life) &&
mv -vT "$folder" "$folder-before-$(date +%Y-%m-%d-%H%M%S)" &&
cp -aT "$copy" "$folder" &&
life check
```

When `~/life` is gone completely, there is nothing to put aside, so run only the `cp` line, with the name of your copy: `cp -aT ~/life-copy-2026-12-28-193000 ~/life`.

The block also works when `~/life` is a link to a folder in another place. Then open Life again and start the reminders with `systemctl --user start life-remind.service`.

An open Life says that its folder is gone, and shows the restored data a moment after it is back. When something can't be saved, the line you typed stays open and the reason stands below it.
