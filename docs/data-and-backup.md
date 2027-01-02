# Data and backup

The format of the log, copies, restoring. [All guides](README.md)

Every change is one JSON line in `~/life/events/<device>/<year-month>.jsonl`:

```json
{"id":"2026-12-27T09:12:03.123Z/0/desktop","by":"me","do":"set","kind":"entry","ref":"k3f9a2xq","fields":{"text":"Call Marta"}}
```

Every change has a time, a count for changes of the same moment and the name of its device, and this is its place in the order on all devices. A device takes no line that is more than a day ahead of its own clock, so a year set wrong on one device cannot put a wrong time on later changes everywhere. Such a line stays where it was written and is offered again at every meeting, and both sides say which device to check. The true time of such lines is unknown. The first time Life opens after the clock is right again, it gives them the time of that moment in their old order, says so ("The clock of this phone was about a year ahead. 3 changes from then now count as made today.") and keeps the old lines in a `.ahead` file beside the log. So they win over changes that another device made to the same fields before that moment, and lose to later ones. When Life cannot tell alone whether its clock was ahead or is behind now, because all its lines or those of another device are ahead too, it moves nothing until it meets a device whose clock agrees.

A device writes its own changes only to its own folder, so copying folders between devices never causes a conflict. All devices combine the same events in the same order. When two devices change the same field, the newest change wins and the older one stays in the file.

Life makes a new data folder and the files in it readable only for you. It does not change the rights of a folder that is there already: when others who use the computer can open it, `life check` says so and how to close it.

`life schema` prints every kind and its fields. `life check` finds damaged lines, and `life check --repair` moves them into a file beside the others, such as `2026-12.damaged`, so that the warning goes away. A line that a newer Life wrote is not damaged: it stays in its place, and Life says to update. `LIFE_DIR` changes the data folder and `LIFE_DEVICE` the device name.

Something of several days is one record with `day` and `last_day`. `minutes` says how long something takes on its day; without it nothing is invented in the data.

A repeating task or event is one record with a rule in plain words, such as `"repeat": "every 3 days"`, and `day` is its next date. One of its dates gets a record of its own, `k3f9a2xq/2026-12-27`, only when it was finished, skipped or changed, so two devices that finish the same date write the same record. `order` keeps the place of a task or a list that was moved by hand. It is a short text that sorts between the two neighbours, so moving one task changes one record. Without it a task stands where it was added.

Finished time in Monk mode is a `focus` record: `day`, `minutes`, the `time` it began, the `entry` or `habit` it was for, and `round` when it was a whole round of the timer. Its name is made of the moment it began and the device, so two windows or a crash never save the same round twice, and two devices never mix theirs up. The lengths are `setting` records: `focus-round`, `focus-break`, `focus-long-break`, `focus-rounds` and `focus-next`.

A habit with an amount has `amount`, `unit` and `portion`. Each press is a `portion` record of its own, such as `"habit": "k3f9a2xq", "day": "2026-12-27", "amount": 1, "of": 8`, and a day is the sum of its portions. Two devices that add to the same day offline lose nothing, one `u` takes back one press, and `of` keeps what was asked for when you change the habit later. A `check` record, `<habit>/<day>`, means the whole day. Time in Monk mode is added when the page is read and not stored twice.

A countdown is a `countdown` record: `day`, or `02-29` without a year, `type` (`day`, `birthday`, `anniversary`, `since`), `show` and `pinned`. When a task was finished is not stored: it is read from the event that changed its `state` to `done`.

A changed field of the matrix is a `matrix` record, such as `"place": "important", "priorities": ["high"], "date": "later than 7 days"`. What it leaves out follows the usual rule, and all devices share it.

An attached folder or file is an `attachment` record with its `list` and `path`. A path in your home folder starts with `~`, so it fits another computer with the same folders.

A filter is a `filter` record, such as `"title": "Work this week", "lists": ["work"], "dates": ["late", "next 7 days"]`. A task fits when it fits every part, and a part that is left out does not matter. All devices share your filters.

The note about you is one `about` record for each line, such as `"text": "I work best in the morning", "order": "m"`. You read and edit it as one text, and only the lines you changed are written, so two devices that change different lines lose nothing.

The view of each list, how it is grouped, sorted and folded, what the Calendar shows, which smart lists stand beside your tasks, the file manager and what you opened lately from the search window, is kept on this computer in `~/.local/state/life/views.json`. Which reminders were already shown is kept on this computer in `~/.local/state/life/reminders.json`, what the timer runs now in `~/.local/state/life/focus.json`, and the place you chose for the light of the day in `~/.local/state/life/place.json`. All four are outside the data, so they are not synced.

### Copy and restore

```sh
life backup
```

copies everything of your data folder: the changes of all devices, damaged lines and lines of a wrong clock that were kept aside, what an assistant waits for, and any file you put there. The copy is read back and compared byte by byte before it counts. Life, the reminders and the sync may go on meanwhile. After a power cut or on a full disk there is no half copy that looks whole. Copies are in `~/.local/share/life/backups`, readable only by you. They are not encrypted.

| Command | What it does |
| --- | --- |
| `life backup` | A copy on this computer |
| `life backup /run/media/me/USB` | A copy in the folder `life-backups` of another disk. This is the one that helps when the computer is lost |
| `life backup list` | Every copy, and whether it is still whole. With a folder after it, the copies there |
| `life restore` | Goes back to the newest whole copy of this folder on this computer |
| `life restore <copy>` | Goes back to the copy you name, by its name in the list, its folder, or the folder of the disk it is on. `.` is the folder you stand in. A copy of `~/life` made by hand works too |

**Not in a copy:** keys, the list of your devices and the settings of this computer, because they are outside your data. Files and folders that a project only points to are not copied either, nor are links to other places. A new computer joins your phone with a new code.

**Old copies** go by themselves: one for each of the last 7 days, 4 weeks and 12 months that have a copy stays, and everything of the last 2 days. Life removes only a copy that has its seal, `life-copy.json`, and is byte by byte what Life wrote. A copy to which you added a file stays, and so do the copies of another computer or another data folder on the same disk. An older copy goes only when every change in it is also in the new one. So when changes disappeared from your data, Life says so once and the copies that still have them stay until you delete them yourself. When your data has a damaged line, Life makes the copy, says so and removes nothing.

**A restore** first shows what would come back, go away and change, and waits for `yes`. Then it copies what you have now under a name such as `before-restore-2026-12-31-193000`. This copy is never removed by Life. The changes made after the copy are not deleted: Life takes them back with new lines, like pressing `u` once for each of them, and adds the lines that are missing here. So Life may stay open, nobody's line is overwritten, and `life restore before-restore-2026-12-31-193000` goes back to how it was before. When it stops half way, it says what was done until then: run it again. Your own files get their content back and keep the rights they have now, or had when they were copied.

**A copy of other data**, of another folder or another computer, is taken only when you name it or its disk, and `life restore` says so before it asks. On a new computer without data this is the way: `life restore /run/media/me/USB`.

**What a newer Life wrote** after the copy: a change of a kind that this Life does not know at all stays as it is now, and a change it can read in part goes back with the rest. `life restore` counts both before it asks. It is better to update Life first.

**Your other devices** go back too, at their next sync, because a restore is made of new changes. Only what was written there and had not come to this computer yet stays. It is different when the data folder is gone completely: then Life knows nothing of the newer changes, and those that your other devices have come back at the next sync, so you have the newest again. `life restore` says before it asks which of the two will happen.

If the present data is on a disk that is away, Life does not make a new folder in its place and says so. `life check` ends with a line about the last backup on this computer.

### To read everything without Life

```sh
life export
```

writes all your data as Markdown into `~/life-export`, or into the folder you name: goals, tasks, projects, money, health, habits, journal, library, time in Monk mode and the note about you. Begin with `README.md` there. Each file has a summary, and below it every record with all of its fields, for a person or an LLM. It is a copy to read: what you change there does not come back into Life. The next export replaces the folder, but only when it is exactly as Life wrote it. Life never writes into a folder with files that it did not make. Text of several lines stays as you wrote it, line by line. Of a link only the name of the site is told, since an address can open a private page.
