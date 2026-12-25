# Architecture

How the app is built and why. Written on 25.12.2026, before most of the code: a part that exists says where it is, the rest is what to build. Change this page in the commit that changes the design.

## Processes

```text
 window (GPUI)  ─┐                      ┌─ host ── claude
 kit (command)  ─┼── socket ── engine ──┼─ host ── codex app-server
 phone page     ─┘               │      └─ host ── an ACP agent
                              journal
 window ── hc ── herdr-core ── terminals
```

| Process | Lives | Job |
| --- | --- | --- |
| **Window** | while it is open | Draws. Keeps nothing that would be missed after a crash except the place of the window |
| **Engine** | from the first window until nothing is open and no agent works | Chats, queue, journal, files, git, sessions, search. The only one that writes the journal |
| **Host** | as long as its agent | Starts one agent, numbers every line in both directions, keeps those the engine has not acknowledged, ends the agent with everything it started |
| **herdr-core** | by itself | Terminals, as in Herdr today |

The engine, the host and the command `kit` are one small binary beside the app: the window's binary would load the graphics frameworks into each of them.

**Why the engine is not inside the window.** Agents work for hours and the window is closed, updated and crashes. herdr-kit has this split and it proved itself.

**Why a host per agent.** An update or a crash of the engine then leaves the agents working, and one mechanism covers both this and “restart in the middle of an answer”. Ghostex does the same. A file and a named pipe in place of the host would do on a Mac, but lose the exit code and do not exist on Windows.

**Why one Codex process per chat.** herdr-kit runs one for all. Apart, a crash hurts one chat and a host has one talk to number. The price is 27 MB each (`footprint`, codex-cli 0.180.0, just started), and only for chats that work or rested a short while ago.

## Surviving a restart

A turn is recovered by replaying it, so there is one code path, not a special one that is only used on bad days.

1. The bridge of an agent (`crates/agents`) changes only by the lines that went between the app and the agent: `heard` and `wrote`. Time is given to it with the line.
2. What to write is a comparison, not a reaction: `next` looks at what the person wants and at what the agent was told already, and changes nothing. So a bridge that stands where the last one stood asks for the same lines, and for none that were written.
3. The host (`crates/engine/src/host.rs`) numbers what the agent wrote and what was written to it, in one sequence. The engine learns of its own line when the host tells it back with a number, and asks `next` again only when all its lines are back.
4. The state of the bridge and of the conversation can be saved after any line. The engine saves both with the number of the last line in one transaction, at once when the person did something or the state of the chat changed, else once a second, and then acknowledges. The host keeps what is not acknowledged.
5. An engine that starts loads the state, asks the host for the lines after the saved one and goes on. The same code runs on good days and on bad ones.

A message is in the queue, and the queue is on the disk, before the agent hears it; it leaves the queue when the host has given it a number.

| What breaks | What happens |
| --- | --- |
| The window | It connects again and says which change it saw last |
| The engine | The replay above |
| The host or the computer | The turn is marked as broken off. The text is there up to the last save, at most a second old; the queue stays |
| A message was given to an agent and no answer shows whether it was heard | It is marked “not confirmed”, with the choice to send it again. The app never repeats it by itself |
| There is no engine for long | At 32 MB of kept lines the host stops reading and the agent waits. After an hour without an engine and without a word of the agent the host ends it |
| An agent does not hear a stop | After 5 s its host ends it with everything it started; the next message goes to a new one in the same conversation |
| An agent ends before it heard the message | The message stays in the queue, the chat says why, and nothing is tried again until the person sends |

## One conversation for all agents

Two parts, as in bb:

- **Bridge**, one per protocol: Claude Code (`claude -p`, stream-json), Codex (`codex app-server`), ACP. It knows the dialect and nothing of the chat. Differences between ACP agents are data plus optional methods, one row per agent.
- **Assembler**, one for all: owns ids, order, the beginning and the end of a turn, open steps, questions. A bridge says “this step ended”; whether the turn is over, the assembler decides.

What a bridge can say, and no more: a turn began or ended (done, stopped, broken with a reason), text or thought grew, a step began, changed or ended, a file change, a question or a permission is asked or withdrawn, the plan, the background work, context and limits, the title, the session's id, what the agent can do, a line it does not know. The last kind goes to the protocol log and is counted: it shows what an update of an agent changed.

**Capabilities** are data that a bridge declares: steering into a turn, images, modes, models, going back, branching, stopping a background task. The window asks for a capability, never for the name of an agent. A live session may narrow the declaration, never widen it. What a child thread may do is the intersection with its parent.

**Protocol log.** The last lines of every host can be saved to a file, with a command that takes the person's words and paths out. A saved log is a test: it is replayed through the bridge and the result compared.

## Journal

`crates/engine/src/journal.rs`. SQLite, one file, written by the engine alone, in WAL mode. Tables: `chats` with all of a chat but its items as JSON (settings, queue, what is asked, the bridge, the host), `items` by chat and place, `facts` (what the agents offer).

- A window that connects gets the last screens whole, and changes after that. There is no numbering of changes to catch up by: 200 items are sent sooner than a gap is worked out.
- The items of a chat are in memory while somebody looks at it or its agent runs.
- For a chat opened here the journal is the truth: it keeps errors, notes and marks that no agent's file has, and a long talk opens without reading tens of megabytes of JSON. The agents' own files are read only: a past session is imported when it is opened, and what a terminal added to it since is imported by the ids of its records.
- Each version of the schema has a migration with a test that opens a file of the version before.

## Between the window and the engine

One protocol for the window, `kit` and the phone, `crates/talk/src/wire.rs`: JSON, a line each, over a Unix socket and WebSocket for the phone. The first message names the version; an engine of another version is asked to leave, and the hosts wait for the new one.

The engine (`crates/engine/src/engine.rs`) is one loop on one thread without locks: what clients ask, what hosts tell and what the clock says go through it one after another, so a socket's order is the order of the changes. What may take long runs on a thread of its own and comes back as an input. Tokio is not needed.

The window asks for a chat and gets its last screens, older ones as the person scrolls. A change comes as “items from this number on”, and the feed turns it into the one change of rows that the list hears. Changes are sent at most once per 16 ms per chat.

## Feed

`crates/feed`: `Blocks` cuts Markdown, `Rows` lays the items of a chat out in rows, `Feed` draws them.

- **A row is one block of Markdown**, or 40 lines of a long code block, or one step. Never a whole answer. Only what is near the screen is parsed and laid out.
- **A settled prefix and an open tail.** A block is settled once a complete line has begun another one after it; a closed code block at its closing line. A new word parses only what is not settled. A property test compares every step of 59 ways of cutting a text with one parse of the whole.
- **One change per event**: which rows were replaced and by how many. The list is never rebuilt.
- **Following the end is an intent**: it ends when the person scrolls up and returns at the button or at the end itself.

Measured on 26.12.2026, MacBook Pro with 12 cores and 24 GB, release build, `cargo run --release -p feed --example cost -- --check`. Milliseconds of the main thread per frame with real text layout, without the graphics card:

| 5,000 turns of `talk` items | half | 95th | 99th | worst |
| --- | --- | --- | --- | --- |
| Scrolling up, 5,000 px a second | 0.9 | 1.6 | 1.8 | 2.6 |
| Six screens a frame | 2.4 | 2.8 | 2.9 | 2.9 |
| Scrolling while an answer streams below | 0.9 | 1.5 | 1.7 | 1.8 |
| Following an answer as it streams | 1.0 | 1.4 | 1.6 | 2.0 |
| The last tenth of one answer of 457 KB | 1.0 | 1.7 | 1.9 | 2.3 |
| The last tenth of a code block of 10,000 lines | 1.1 | 1.5 | 1.6 | 1.6 |

A chat of the last 200 items opens with its window in 11 ms. All 5,000 turns, every one scrolled through, are 116 MB over an empty window. An answer costs the same at its beginning and at its end. So the feed stays on GPUI's list and on `TextView`; no text layout of our own is needed.

**The font of code is a budget matter.** In Geist Mono, with or without its ligatures, the same frames take 4.6–7.6 ms: CoreText lays a line of it out several times slower than one of the system's SF Mono. So a Mac uses SF Mono, other systems Geist Mono; a font chosen in settings goes through the same check.

Not there yet, and how each is meant to be done:

| What | How |
| --- | --- |
| Colours of code | Off the main thread, a piece at a time; the state of the highlighter at the end of a piece starts the next one. Plain text until then |
| Words appear evenly with a fade | Text that arrived is let out over about 200 ms, on the frames of the screen; `TextView` has the fade. Off with less motion |
| A definition of a link below its use | When a definition settles, the rows that mention it are drawn with it |
| Selecting across rows | `TextSelectionLayer`, as Herdr's chat panels do; text of rows that are not laid out comes from `Rows` |
| Very long tables | Rows of 40 lines under one header, as code |

## Window

`crates/desk`. Four layers, each tested apart from the next:

- `Desk` (`desk.rs`), pure: the list, the page on the screen, drafts, what was chosen for each agent, what a press of the round button means.
- `Model` (`model.rs`): hears the client, keeps the last eight conversations alive so that a switch back is instant, turns a wish into requests. All that outlives a restart of the window – the page, drafts, choices, folders – is in `window.json` of the app's home, written 400 ms after the last change.
- The views: `side.rs` the list, `composer.rs` the field with all that stands over it, `card.rs` what an agent asks, `menu.rs` the one menu that can be open.
- `Shell` (`shell.rs`): puts them together and has the keys. The list and the feed are drawn again only for their own changes.

A row of the list says how the last turn ended and whether the person has seen it. The window tells the engine `Seen` only while it is in front with that thread open, so the mark is one for all windows and the phone.

What an agent asks gets an answer only after its card has stood for 350 ms: a press meant for what was there before gives no permission.

`tests/window` drives the window with keys and presses: with an engine played by the test, and with the real one and stand-ins, where the window closes and the engine crashes within one answer. `examples/shots.rs` takes pictures of it in both themes and languages without a screen.

## What of Herdr stays

| Part | Fate |
| --- | --- |
| Terminals: `src/terminal.rs`, `vt.rs`, `sprites.rs`, `links.rs`, `crates/ghostty-sys` | Stay. Beyond each other they need only the core, settings and keys |
| The core and its client: `hc.rs`, `core_bin.rs`, `remote_shell.rs`, `wsl.rs` | Stay |
| `keys.rs`, `settings.rs`, `place.rs`, `alert.rs`, `badge.rs`, `sound.rs`, `macos.rs`, icons, themes | Stay |
| `vendor/` with GPUI and gpui-kit | Stay, taken from upstream |
| `window.rs`, `layout*.rs`, `mirror*.rs`, `mods.rs`, `crates/herdr-shell`, `defaults/mods`, `defaults/frame` | Replaced by the native window, then removed |
| `telemetry.rs`, `feedback.rs` | Go: nothing leaves the computer |
| `update.rs` | Off: it would bring Herdr's builds. An update of our own is a later piece |

**The native window grows beside the old one**, as a program of its own, `herdr-native` in `crates/desk`, until it can do what the old one does. It has its own id, home and engine, so it never meets the ordinary Herdr, builds in seconds and is covered by `check-native`. In stage 5 the terminal, the core's client and the keys become crates that it uses. The old window and QuickJS leave the build in stage 6.

**JavaScript mods go.** The owner asked for everything native, and a panel in JavaScript would bring back the engine, its memory and its pauses. What is lost: other people's panels. What a mod did without drawing, a program can do over the socket, as `kit` does. Themes stay files that the person edits.

## Crates

| Crate | Holds | May depend on |
| --- | --- | --- |
| `talk` | The conversation: items, events, assembler, messages between processes. Pure | nothing of ours |
| `agents` | The bridges and the table of ACP agents. Pure | `talk` |
| `engine` | Hosts, journal, chats, files, git, sessions, `kit`; the binary | `talk`, `agents`, `client` |
| `client` | The way to the engine: starts it, comes back to it, asks nothing twice | `talk` |
| `feed` | Rows of a conversation, the list, colours, icons, the words of the interface | `talk`, GPUI |
| `desk` | The window; the program `herdr-native` | `talk`, `client`, `feed`, GPUI |

`talk` and `agents` have no clock, disk, network or tasks: their tests are tables of lines and results, and both have one that saves and reads back before every line of a turn. `crates/engine/examples/stand-in.rs` speaks as Claude Code or as Codex, by the name it is started with; `crates/engine/tests/whole` runs the engine, the hosts and the stand-ins as the programs they are and ends them at bad moments. `scripts/check-native` runs all of it.

Own crates are for macOS and Linux so far. Windows needs in `engine`: Unix sockets through `uds_windows`, as Herdr does, a job object in place of `kin.rs`, and the program's search in `programs.rs`.

## Merging upstream

Until stage 6 upstream is merged whole, at the end of a stage: our code is in its own crates and folder, and Herdr's files carry only small marked hooks (`// herdr-native:`). After the old window is gone, only the parts that stay are taken: terminals, the core's client, keys, platforms, `vendor/`. A fix we make in such a part is kept as a commit of its own, ready to be offered if the owner wants that.

## Budgets

A figure over its budget turns the check red and stops the feature. The left column is Herdr with herdr-kit on the same computer, from the [journal](plan.md#journal).

| Figure | Today | Budget | Checked by |
| --- | --- | --- | --- |
| Window, core and engine, five past threads open | 219 MB | 150 MB | `bench/measure.ts` |
| The same with three agents talking, without the agents | 224 MB | 170 MB | the same |
| A host, also after an answer of 20,000 words | – | 3 MB | `check-native --cost` |
| Processor at rest, 100 is one core | 3–4 % | 1 % | the same |
| Processor with three agents talking | 7.5 % | 5 % | the same |
| Start, until the window is on the screen | 519 ms | 400 ms | the same |
| Main thread per frame, long talk scrolled, 95th and worst | 12.9 and 26.3 ms | 8 and 16 ms | the same |
| A frame of the feed without a window, 99th | – | 4 ms, six screens a frame 8 ms | `cost --check` |
| A thread of 5,000 turns, from the press to its first frame | – | 100 ms | `bench/measure.ts`, from stage 4 |

The 4 ms leave half of a 120 Hz frame to the rest of the window and are more than twice what the feed takes now, so that a busy computer does not turn the check red.
