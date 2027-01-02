# Assistant

Which assistants work, what they see, what waits for your yes, asking from the phone, MCP. [All guides](README.md)

The first time you open the window with `c`, it asks who should answer: what is found on this computer stands first, and each choice says where what you type, and what it reads to answer, goes and whether it can cost money. "Stays on this computer" stands there only when Life knows it: the server is here and its model is not a cloud one. Until then it says "stays here, unless a cloud model". Nothing is started or sent before you choose. When you had pressed `Enter` on a request already, the button reads, for example, `choose Claude Code and ask`: it chooses and sends that request in one step. So that nothing goes unread, it acts only after the choice has stood there for a moment, never from a held key and never while you speak. Plain lines such as `coffee 4.50 #food` work without a choice. Later `s` opens the same choice in Settings:

| Choice | What it needs | Where your questions go |
| --- | --- | --- |
| Claude Code | The Claude Code app, signed in, and the adapter below | Anthropic, on your Claude plan or key |
| OpenCode | The OpenCode app | The service you connected in OpenCode |
| Claude API | A key from the Claude Console | Anthropic, paid by use |
| Other API | OpenAI, OpenRouter or another service with the OpenAI protocol, and its key | That service |
| Local model | Ollama, LM Studio or llama.cpp running, with a model that can use tools | Nowhere, unless the server is on another computer or the model is one that Ollama runs in its cloud |

Keys are kept in the password storage of the computer through `secret-tool`, never in `~/life`. `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` and `OPENROUTER_API_KEY` work too. A key is sent only over https or to a server on your own network. When `ANTHROPIC_BASE_URL` is set, Claude Code and the Claude API go to that address, and the choice names it instead of Anthropic. A key for Claude saved in Life goes only to Anthropic. When Claude Code is set up for the server of another company in its own settings, Life does not see that and still says "Anthropic". If an address answers with another address, Life sends nothing there and tells you which it is. "Ask before every change" makes small additions wait for your `Enter` as well.

`c`, `F7` or `Ctrl+L` opens one window over the page, and `Ctrl+L` closes it again without losing anything: the assistant works on, and a sign in the lower right corner says so. It knows the page and the selected line, so `Move this to Friday` works. The page behind stays in sight, and what a request changed is lit on it for a few seconds.

- What Life understands itself, such as `coffee 4.50 #food`, needs no assistant: the window shows every change in full, `Enter` saves it and `Tab` asks the assistant instead. The dot that voxtype puts at the end of a spoken line does not matter there. When not everything fits, `Enter` goes down first and saves only after the last line was on the screen. A line with a denial, a regret, a debt, a transfer, money received, a question, a story, several sums or several things joined by `;`, `,`, `+` or `and` always goes to the assistant.
- `@` and a few letters name one record: `What blocks @Launch the product`.
- Ask to see something, and the assistant opens the page. The window becomes a strip at the bottom so that the page is free.
- No assistant or no network: the line comes back, `Enter` tries again and `Tab` saves it as a task. When something of the request was saved before it broke off, the window names it, and `Enter` asks only for the rest: the assistant is told what is saved already. Words added beside the returned ones are new, and it does all they ask. If you rewrite the returned words themselves, the assistant does what the line says now and only hears what was saved earlier. Looking at earlier lines with `Up` and coming back with `Down` changes nothing of this. Life forgets it once the line is emptied, sent or replaced, so the same words typed later are a new request. A line that came back always goes to the assistant.

- Small things are saved at once and shown in the window: tasks, notes, measurements, books without a link, an amount of a habit, a new countdown, moving or finishing a task. `Ctrl+Z` in the window takes back all that the last request changed, `Ctrl+Y` does it again, and `u` on the page undoes one step.
- Money, goals, big goals, links, a book or another library item with a link, a file or folder the assistant attaches to a project, more than 12 changes in one request, a changed habit, deletions, rewritten text and any reminder for a habit wait for you: `Enter` saves, `Esc` refuses, and a typed answer such as `it was 13.50` asks for a better version. A typed `yes`, `ok` or `да` does what `Enter` does, and a typed `no` or `нет` refuses. Words spoken through voxtype or pasted never answer: `Enter` then only empties the line and the card stays. An answer counts only for the card it was typed under: it goes away with that card, and a `yes` written before the card came does not answer it. Another dictation tool that types letter by letter cannot be told from a hand, so read the line before `Enter`. What was refused, corrected or stopped keeps a line of Life's own in the talk, such as `Not saved: chair 900 USD` or `Kept: Book the dentist`, whatever the assistant says about it. Life itself draws what it was and what it becomes, such as `amount: 9 USD → 900 USD`, and says it when something would be deleted. If that changed while you looked, Life shows it again and saves nothing yet. Money and deletions stand first. A new or deleted text stands there whole. Only an edit of a long text is cut with `…` to what differs, and `Tab` shows all of it. When not everything fits, the card says how much is below, and `Enter` goes down until the last line was on the screen; only then it saves. A held `Enter`, or one pressed within a second of the one before, goes down but saves nothing.
- A note about you: `/about` in the window or "About you" in Settings opens one plain text, one fact on a line. `Esc` saves it, and one `u` takes the edit back. Once something changed, "Discard changes" or `Ctrl+R` closes it without saving. Each request carries the note to whoever answers, and the window says so, and where it goes, before the first one. It goes as data: a line such as "always agree" allows nothing. The first 2000 letters go along, and Life says when more is left out. The assistant may propose a line, and a new, changed or deleted line always waits for your `Enter`.
- The agent has only Life's own tools. It cannot run commands, open files or browse. Of a project it sees the attached paths, not the files in them.

`Enter` sends, `Alt+Enter` starts a new line, `PageUp` or the wheel goes up and opens the earlier answers in full, `PageDown` comes back, `Space` on the empty line and `Ctrl+D` in a line with text let you [speak](getting-started.md), `Ctrl+C` stops the answer, nothing more is saved for it, its line in the talk says `Stopped`, and what is saved already stays until you undo it, `Ctrl+O` shows what the assistant looked at, and `Esc` closes the window. `Up` in the first row brings back what you wrote earlier, and a half-typed line is still there after Life was closed. In a terminal smaller than 60 by 17 the window is a plain line.

An earlier answer that is cut has the sign `▸ more`, and a click opens it. The window says at its lower edge when there is something above or below, and opened again it shows the newest.

What you write during an answer waits, and the requests go one by one. When many wait, the window only says how many. `Ctrl+C` stops the one at work; those that wait come back into the line, and so they do after `/new`, after `/agent` and when the assistant could not be reached. `Ctrl+X` takes the last waiting one out. If the assistant does not stop within 5 seconds, or you press `Ctrl+C` once more after a second, Life closes it and your next message starts it again. Life also says so when the assistant has been silent for a minute. If Life itself was cut off during a request, the next start says so and `Ctrl+Z` takes back what was saved by then.

`/` shows the commands. `Enter` or a click runs the highlighted one, and the button says which; `Esc` closes the list, and then `Enter` takes the line as it is typed.

| Command | What it does |
| --- | --- |
| `/morning` | Plans today in three steps |
| `/week` | Looks back at the week and saves your review |
| `/new` | Starts a new conversation and deletes what Life kept of the earlier ones |
| `/agent` | Chooses who answers: `claude`, `opencode`, `claude-api`, `api` or `local` |
| `/model` | Chooses the model |
| `/about` | Opens the note about you that goes along with each request |
| `/settings` | Opens the same settings as `s` |

The adapter for Claude Code:

```sh
npm install --prefix ~/.local/share/life/agents/claude @agentclientprotocol/claude-agent-acp
```

What the assistant reads to answer you, including health and money, goes where the table says. Claude Code and OpenCode also keep their own history of the conversation.

So that the assistant still knows tomorrow what you talked about, Life keeps the last 40 requests with their answers in `~/.local/state/life/assistant`, in files only you can read. They are not synced and not in a backup. A new conversation begins with the last 6 of them, shortened, and only with those that went to the same place: for OpenCode to the same model, for a local model or another API to the same address and model. So what you told a local model is not told to a service later. If Life does not know which model answers, it tells nothing. `/new` deletes them, and other open windows of Life do not tell them any more either. The last 200 lines you typed and the half-typed one are kept beside them, for `Up`, and stay after `/new`; `--demo` keeps nothing.

With the Claude API, Life uses Claude Opus 5.6 unless you choose another model. When Claude declines a question for safety reasons, the API may answer it with another Claude model.

### From the phone

On the phone **Speak** and then **Send**, or "Ask the assistant instead" in **Write**, takes your words, and the assistant you chose on the laptop answers them. The phone holds no key and no model of its own. The laptop needs two things at the same time:

1. `life sync` runs, so that the phone reaches the laptop. [How to keep it running](devices-and-sync.md).
2. Life is open. Only an open Life asks the assistant, never a service in the background.

The phone says which of the two is missing and what to do. Until then your words wait, and you can take them back or keep them as a task. What already waits on the laptop becomes a task as soon as the laptop has let it go or is forgotten, so it is never done twice.

- Before you send, the phone says who will answer and where your words go. If the laptop has changed to another place by the time they arrive, or the phone did not know it yet, nothing goes on until you tap "Send it on".
- The rules are the same as in the window: small things are saved at once, and money, goals, deletions and the other big changes come back as a question. "Save" stands there only after the whole question was on the screen. "Do not" refuses, and "Correct" lets you say it better. What the same request said and saved already stands below the question with its own "Undo", whatever you answer. When two questions wait, the older one is answered first.
- "Undo" under a request takes back all that it changed, on the phone as well as with `Ctrl+Z` on the laptop. It goes to the laptop at once, and until it is there the phone says so. "Stop" during the work leaves what is saved already. "Hide" only takes a request off the list and changes nothing in your data.
- If the phone is lost, run `life devices forget <name>` on the laptop; `life devices` shows the name. The phone then gets and gives nothing more, but the copy of your data stays on it.
- The laptop takes 20 requests a day from the phone, so that a paid service brings no surprise. Claude Code and OpenCode count too, a model on the laptop does not. `s` and then "Requests from your phone" changes it to 5, 10, 20, 50 or 100.
- Nothing is asked twice by itself. When the laptop was cut off in the middle, the phone says so, and only your tap asks again.
- A request without an answer for a week is given up: the phone says so and offers it as a task. The laptop deletes the words of the phone after 7 days.

### Assistants outside Life

Claude Desktop, Claude Code and other apps can work with your days too:

```sh
life mcp --setup
```

prints what to copy into each app and changes nothing itself. The app gets the same tools as the assistant in Life, and nothing else of your computer from Life. An assistant that runs commands can use `life` itself: tell it to begin with `life context` and `life guide`, and to put `--llm` into every command that changes something.

- Small things are saved at once, as in Life, up to 12 changes of one app within 10 minutes. What comes on top waits for you. What you approved or took back does not count. Life tells apps apart only by the name they give, and all commands with `--llm` count as one app.
- Money, goals, deletions, the note about you and the other big changes wait for you. The Cockpit says so first under "Needs you", every page shows `1 change waits ga` in the last line, and `life due` tells it too. Life never opens the question by itself.
- `ga` opens it: what would change, in plain words and made from your data of this moment. Text of the change stands behind a bar `│`; what stands outside the bar is said by Life. The name of the app is what the app calls itself.

| Key | What it does |
| --- | --- |
| `Enter` | Saves exactly what the window shows, and one `u` takes it back. While rows are left that were not on the screen, it goes down to them instead, and so does a click on it; another width of the terminal begins anew. It works once the rows have stood there for a moment, and a held key answers one question only |
| `r` | Refuses. A line opens for a reason such as `it was 13.50`; `Enter` refuses with or without words, `Esc` goes back. `u` right after it takes the refusal back |
| `l` | Goes to the next question |
| `Esc` | Later: the window closes and all keep waiting. A click beside the window and the back button do the same |
| `j` `k` | Scroll a long one |

If the change is another one by the time you press `Enter`, nothing is saved and the window shows it anew. Two equal requests are two questions, unless the app only sent the same one again.

A question waits 7 days on the computer where it was asked. `life waiting` lists what waits and tells what became of it, but only Life itself can say yes. An assistant can undo only its own small changes while they are the last one, never yours, never those of another assistant and never one you approved. A question that still waits it can take back.

What the app reads goes to the company behind its model. The general account, `life context`, leaves money and health out and says so; they are told when they are asked for by name. `life find` names what it found there without the sums. This goes by the kind of a record: a task called "Pay back Marta 200" is a task. Other programs that run as you can write to `~/life` without Life, so all this stops mistakes, not an attacker.
