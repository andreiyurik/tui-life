# Projects and their files

A desk with the files and the next step of every project. [All guides](README.md)

A project is a list of tasks with folders and files attached to it, so the Kanban board, the calendar and the timer work for it as they are. `0` opens a desk. At the top lie the folders of your projects in the colors of their lists, below them the things of the chosen one as sheets, the one changed last first: a folder, a table, a document, a photo. A yellow note holds what is left to do and, below, the goals these tasks lead to. A click on a goal opens it.

Under the note stands what is selected, with its full name. A photo, table or text is seen there without opening it, when there is room: `xlsx`, `xls`, `ods` and `csv` as a table, photos in full color where the terminal can show them (foot, kitty, Ghostty, WezTerm), and notes as text.

The piles at the right, such as Tables, Photos and Documents, hold the files of every project together, by month, the newest first. When there are more than three kinds, the two largest keep their piles and the rest lie together in Other files.

`Plan.xlsx`, `Plan v2.xlsx` and `Plan copy 2026-12-10.xlsx` in one folder are versions of one file. Only the one changed last is shown, with another sheet behind it. A click on that sheet or `z` lays the older ones beside it. In a very small window the desk is a plain list.

Files stay where they are. Life keeps only the path, and never moves, changes or deletes a file.

| Key | What it does |
| --- | --- |
| `+` | Attaches a folder or a file. Type a part of its name, or a path such as `~/Doc`; `Tab` goes into a folder. `Enter` attaches, a second `Enter` takes it off, and the window stays for the next one until `Esc` |
| `h` `j` `k` `l` | The folder, file or task beside, below or above |
| `Tab` | From the folders to the files, then to the note |
| `Enter` | Goes into the project, opens a file in its program, opens a folder in the file manager, opens a task or a goal. A second click does the same |
| `Space` | Looks closer at a file over the whole page. There `j` and `k` go to the next file, `J` and `K` scroll, `h` and `l` move through the columns of a table, and `Space` or `Esc` closes it |
| `z` | Shows or hides the older versions of a file |
| `Esc` | Back to the folder of the project |
| `y` | Opens the folder of what is selected in the file manager |
| `o` | Opens the note of the project in Obsidian, or your vault when the project has no note |
| `S` | Chooses the file manager |
| `gl` | Opens the list of the project on the Tasks page |
| `a`, or a click on "a adds a task" | Adds a task to the chosen project. `+ New project` on the desk adds a project |
| `i`, `p`, `dd` | Renames a project, gives it a color, archives or deletes it. On an attached folder or file `dd` takes it off, and the files stay. A goal is dropped on Goals |

`project Blog ~/Documents/blog` in the line makes a project with its folder at once, and does the same for a list you already have. A project may have several folders and single files.

The file manager is the one your system uses for folders, until you choose another with `S` or in the settings (`s`). A manager that runs in the terminal, such as tfm, Yazi, ranger, nnn or lf, takes the place of Life until you close it. The choice belongs to this computer, and the attached paths to your data: a folder that is not on this computer is shown as missing.

The page reads the names, sizes and dates of the files when you open it and when you come back to the window. Hidden files, `node_modules`, `target` and similar folders are left out.

### Kanban of projects

`v`, or a click on Kanban at the top right, shows every project as a card in one of four columns: Idea, Active, Waiting, Done. Life remembers which of the two you use.

A card says what to do next, when, how much is done, the focused time of this week and the goal it leads to. A project without a next step says so, and so does one that nobody touched for a week. A waiting project says what or whom it waits for and when to ask again. On that day it also stands under Needs you in the Cockpit.

| Key | What it does |
| --- | --- |
| `>` `<` | Moves the project to the next stage or the one before. `<` on an idea takes it off the board, back to Other lists, and nothing is lost. `u` takes it back |
| `D` | Finished: straight to Done. It says how many tasks stay open |
| `w`, or a drag | Carries it to any column: `h` `l` choose, `Enter` puts it there, `Esc` leaves it |
| `h` `j` `k` `l` | The card beside, below or above |
| `Tab` | From the cards to the other lists and back |
| `Enter` | Its tasks. A second click does the same |
| `Space` | Everything about it on one page, the facts an LLM reads too. `J` and `K` scroll, `j` and `k` go to another project |
| `a`, or `+` beside a column | Adds a step to the project, or a project to the column |
| `f` | Starts to focus on its next step |
| `m`, or a click on the date | Another day to ask again |
| `e` | Its stage, what it is for, what it waits for |
| `z` | Shows and hides older finished projects |

A decision or a fact worth keeping is one line: press `a` on the chosen project and type `decision: One page first` or `fact: Olga makes the photos`. From any other page name the project, or a section of it, as in `decision: One page first ~website/texts`. A name that is not there is not saved: the window says which one is the nearest. Without the colon the line is an ordinary task. `Space` shows them on the page of the project, and the Journal keeps the day.

Waiting asks one question: `photos from Olga 8 jan`. Without a day Life asks again in a week.

A list with files stands under Active when it has tasks and under Idea when it has none, until you move it. A plain list such as Groceries stays in the line Other lists below, and `>` puts it on the board. In a small window one column is shown, and the names of the others with their counts stand above it. An amber count means that something there is late or quiet.
