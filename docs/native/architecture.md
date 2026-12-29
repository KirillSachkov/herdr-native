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

Start the service with `herdr-native-engine engine`. Without a command it prints help and exits without opening a home. `--version` also prints the wire version. The window opens `engine.log` in `HERDR_NATIVE_HOME` privately before spawning the engine. A log over 1 MiB starts over at the next launch. Unknown wire names from agents are logged once per agent and name with a ceiling of 512 names per engine run. A malformed Codex message contributes no payload. Explicit protocol tracing is separate.

**Why the engine is not inside the window.** Agents work for hours and the window is closed, updated and crashes. herdr-kit has this split and it proved itself.

**Why a host per agent.** An update or a crash of the engine then leaves the agents working, and one mechanism covers both this and “restart in the middle of an answer”. Ghostex does the same. A file and a named pipe in place of the host would do on a Mac, but lose the exit code and do not exist on Windows.

**Why one Codex process per chat by default.** herdr-kit runs one for all. Apart, a crash hurts one chat and a host has one talk to number. The price is 27 MB each (`footprint`, codex-cli 0.180.0, just started), and only for chats that work or rested a short while ago.

## Sharing the Codex server

Start a fresh engine with `HERDR_NATIVE_SHARED_CODEX=1` on macOS or Linux to share the built-in Codex CLI. It needs the [app-server](https://learn.chatgpt.com/docs/app-server) Unix listener. WSL, custom commands and custom environments keep independent processes. A launch or protocol error is reported to that chat. A half-sent turn must never be resubmitted to another process.

The first conversation or catalogue, history or limit request starts one supervisor. A launch worker verifies the local peer of the control and data sockets through OS process identities, start times and parentage. Codex may publish the address via a link to a [private socket directory](https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/uds/src/daemon_directory.rs#L13-L37). Only the link inside this home can be retired. Each host inherits one connected socket. Account reads have a separate connection. A thread becomes ours through the reply to its opening call or through a spawn item from a known parent. Broadcast thread announcements grant no access. Each host numbers its own traffic, interrupts its own turns and unsubscribes on exit. The supervisor survives a rolling engine handoff. An explicit stop retires the supervisor too. OS command memory and listening ports cannot reliably be assigned to individual threads under one server, so those per-chat features stay unavailable for shared Codex commands.

On 28.12.2026, Apple M4 Pro, macOS 27.0.1, debug engine and codex-cli 0.180.0, four prepared idle sessions occupied **123.0 MB** with four servers and **51.0 MB** with one. Medians of three paired runs, including the engine and all its descendants (9 and 7 processes). Build with `cargo build --locked -p engine --bins`, run `bun bench/codex.ts`, repeat with `--reverse` and repeat in the original order. Each arm uses a fresh offline home. `proc_pid_rusage` measures physical footprint in decimal MB two seconds after the last idle session. No window, provider prompts, sign-in or streaming load.

## Surviving a restart

By default the next engine reconnects to verified open hosts. To retire them after a crash as in Kit, start the next engine with `HERDR_NATIVE_ON_CRASH=stop`. The engine lock admits one owner. A single transaction marks the current list generation active. A clean exit clears the marker, including transfer to another build. Only an unclean exit from the immediately preceding generation can trigger retirement. A missing marker in an older journal cannot trigger a stop.

Before accepting clients, the replacement replays existing hosts, records their final lines, ends the agents and retires a shared Codex supervisor. A partial response stays in the chat. The queue and any armed sends wait for review. A shell in a different home or a separate login session stays alive. This uses the private host channels and the same process identity checks as ordinary shutdown.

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

What a bridge can say, and no more: a turn began or ended (done, stopped, broken with a reason), text or thought grew, a step began, changed or ended, a file change, a question or a permission is asked or withdrawn, the plan, the background work, context and limits, the title, the session's id, what the agent can do, a line it does not know. Claude Code does not tell its title but writes it into the record of the session: the engine reads the end of that file after a turn, again after 1, 2, 4 and 8 s while there is none, and once when it starts. The last kind goes to the protocol log and is counted: it shows what an update of an agent changed.

**Capabilities** are data that a bridge declares: steering into a turn, images, modes, models, going back, branching, stopping a background task. The window asks for a capability, never for the name of an agent. A bridge can narrow its offer for a live session. ACP steering also needs a positive answer from that session. The engine exposes it in `Head.steers` alongside the usual agent-level `can.steer` and checks it again before injecting a message. Slash commands on ACP wait in the queue. What a child thread may do is the intersection with its parent.

**What an agent offers in a folder.** Skills belong to folders, and a new thread has no agent yet. For Claude and Codex the engine starts the program apart from any conversation, asks for its models and commands and ends it (`crates/engine/src/offers.rs`). What it told is kept in memory by agent and folder: told at once when asked for, asked anew when older than 30 s. Models go to the journal.

**Protocol samples.** A diagnostic engine can [save filtered packets and replay the bridge offline](#protocol-samples).

### Changing the agent in one thread

The window keeps the proposed agent with the draft. The Pass request binds it to a message ID. The running agent owns its questions and jobs until it finishes. The host then exits and the engine opens the destination session. The first accepted message changes the speaker in the list and the feed. A failed launch or a rejected first message restores the previous settings, session and context meter. A message left uncertain on disconnect is never retried automatically. The new access is capped at the old one.

The queue keeps each destination with the message. An empty field's send shortcut never authorises interrupting another agent. The explicit button checks the recipient and turn at the engine. A message due behind background work remains visible and editable on both a full watch and a later update. Only the explicit interruption requests cancellation of those jobs. A manual stop leaves the message queued. Escape closes an enlarged image, a search and an edit in that order even if the pointer moved focus to the feed.

The context meter tracks the active model separately from the person's choice. Claude CLI 2.1.257 and newer can report the next automatic context window after a measured turn. The bridge records a summary-only query through the ordinary host pipe. Matching replies can update capacity and token count. A change of agent, model, session or newer message invalidates the query. Older or unknown versions use local data. Resuming a session reuses only explicitly chosen settings.

The journal keeps the agent, session, settings and end position of each previous agent. The next one gets a private excerpt of up to 48,000 characters, including the first request, tasks and recent work. Tool output is confined to the last turn, 1,500 characters per tool and 8,000 overall. A returning agent gets only what it missed. A copy or edit spanning agents, or an ACP edit, starts fresh from the retained journal prefix. The search and kit commands recognise earlier session IDs. A single external transcript cannot replace a multi-agent journal.

When a returning agent reports its session missing, the journal retains the old ID for lookup. A notice explains that a retry starts a new session with a summary from the beginning. Read failures leave the original ID in place. The notice arrives on attempted resume. Wire version 16 distinguishes both cases without relying on the language of the window.

## Journal

`crates/engine/src/journal.rs`. SQLite, one file, written by the engine alone, in WAL mode. Every writer connection requests [FULL synchronization](https://www.sqlite.org/pragma.html#pragma_synchronous) and on macOS [fullfsync](https://www.sqlite.org/pragma.html#pragma_fullfsync). The engine commits changes before acknowledging commands. Streaming text can still be batched until the next save. Tables: `chats` with all of a chat but its items as JSON (settings, queue, what is asked, the bridge, the host), `items` by chat and place, `facts` (the models of the agents). A closed chat stays in it with the time of its closing, out of the engine's memory, until it is opened again; one in which nothing was said is deleted.

- A window that connects gets the last screens whole, and changes after that. There is no numbering of changes to catch up by: 200 items are sent sooner than a gap is worked out.
- During a switch the leaving host cannot refuse a message addressed to its successor. A new host starts with a flag in the journal. The engine clears it and commits before writing to that host. Recovery gives an unseen listener up to a second to bind. If it is still missing, only a new run with that flag and zero frames can start again automatically. Older records and uncertain sends use the normal failure path. The host can serve a replacement engine even after losing its startup pipe.
- The engine validates the key and agent before restoring a thread. It reads item positions in order when the history is first needed. A bad record stays in SQLite and its ID stays reserved. The first such failure saves a private `journal.broken.db` beside the live file using `VACUUM INTO`, which includes committed WAL pages. A later failure leaves that copy alone. Snapshot failure is logged and healthy chats remain available.
- The items of a chat are in memory while somebody looks at it or its agent runs.
- For a chat opened here the journal is the truth: it keeps errors, notes and marks that no agent's file has, and a long talk opens without reading tens of megabytes of JSON. The agents' own files are read only: a past session is imported when it is opened, and what a terminal added to it since is imported by the ids of its records.
- Each version of the schema has a migration with a test that opens a file of the version before.

**Past sessions** (`crates/engine/src/past.rs`, readers in `crates/agents`). Claude Code's are files, Codex's come from its own program. A search reads the head and the end of each Claude file once and keeps what it learned in an index by size and time, so the next search reads only what has changed. The engine looks for the session among its chats, closed ones too, before it makes one: the window then hears which thread it is, so a session never becomes two.

**Going back and copies** (`Start` and `Redo` in `crates/engine/src/chat.rs`). A message that is said anew waits, in the journal, for the end of the turn and of the agent's program; then the items are cut and the next program begins at that place: Claude Code with `--resume-session-at` the record before the message, Codex with `thread/revert`, or `thread/fork` for a thread that can't be cut. A copy has its items at once and gets a conversation of the agent's own with its first message, so one that nobody writes in costs nothing. Until then it depends on the conversation it is copied from: when that one goes back, it is the one that moves on into a new conversation; when it goes on, the copy remembers the turn before which it ends.

**Projects** are a fact of the engine, so the window, the phone and the agents change one list: pinned, added, taken out, and the days of last use. A project is a whole repository with its worktrees (`crates/client/src/place.rs`).

## Between the window and the engine

The window, `kit`, the phone bridge, maintenance and the command line use a private Unix socket. Wire 32 requires a fresh first line before any JSON. The engine holds its lock while publishing a private `engine.key` beside the socket and removes both names on exit. Clients connect and read the complete line from a regular file owned by the user. No key is passed in the environment. The remote companion speaks a separate, restricted protocol and never receives the key.

The requests in `crates/talk/src/wire.rs` follow one JSON object per line. A window greeting names the version. An engine of another version can hand over with its hosts intact. For an explicit shutdown use `herdr-native-engine stop` in the same profile. It does nothing when there is no lock holder. A transfer to another engine and a crash are separate from that shutdown. The window owns the page views. Its normal reconnect can start another engine if the window stays open.

The engine (`crates/engine/src/engine.rs`) is one loop on one thread without locks: what clients ask, what hosts tell and what the clock says go through it one after another, so a socket's order is the order of the changes. What may take long runs on a thread of its own and comes back as an input. Tokio is not needed.

The first watch brings at most 200 items. Keys or scrolling close to an edge request another range. If there are too few rows to fill the viewport a request can follow layout. The GPUI list holds absolute positions and the measured height of each row. When less than 0.6 screens of measured rows remain, prepare up to 1.6 screens on each side. The visible rows come first. Beyond them, do up to 20 new measurements per pass. Once the first 400 px above and below a conversation are ready, yield after 0.1 ms of extra work. Markdown files use a line of estimated height for unmeasured blocks. Continue on the next frame. Changes to live text arrive at most once per 33 ms and replace only the changed rows.

A head advertising `paged` supports independent history reads. The reader can start at the beginning, on either side of an item, around a message ID or at a search position. Positions are hints for ID lookups and a timestamp distinguishes reused IDs. A history packet names its request. Leaving the thread, choosing a different result, cutting the conversation or going back to the end retires it. Older engines can still receive a numeric request for previous items.

The current page and a distant section can coexist. Only the live section receives updates. Scrolling down joins the two when their boundary meets, comparing overlapping item identities and keeping live text. A rejected page leaves a retry control on its side of the list. Ten seconds without the page offers the same retry, even when the engine acknowledged the request. Retrying creates a new ticket. Choosing a different jump or returning to live messages retires the previous wait and its timer. An unseen reply gives the return action its label. An upward gesture pauses following. Downward travel to within four pixels of the live end restores it.

The engine asks for a soft limit of up to 8,192 file descriptors and preserves any higher limit. One connection uses a single shared descriptor. At most half the limit and at most 96 slots go to clients, including connections waiting in the inbox and writers finishing a reply. A caller has five seconds to give the first complete request. The listener pauses on resource errors. The window retries after 300 ms, doubling up to 10 seconds until it hears from the engine.

### Commands between threads

A parent receives up to eight ready reports together. The first report starts a one-second collection window. Later reports cannot postpone its end. Each part keeps the author, child id and result, with explicit text boundaries. A broken child holds the group for manual delivery even across a restart, terminal sync, a final parent reply or an automatic retry. A single report keeps its original format.

The engine prepares a private `bin` in its home. Its agents get that folder first on PATH, a thread ID in `HERDR_NATIVE_CHAT` and the path of their engine's home. The same binary answers as `kit` or `herdr-native-engine kit`. A terminal outside the app has no caller by default. Names of file viewers also lead to this binary in the private folder. For a request to start a program, the binary looks past itself on PATH. The window reports the page it shows separately from the conversations it keeps ready. A file request is checked against that page both in the engine and as the file arrives.

The stable ID belongs to the thread in the journal. Both current and earlier agent sessions resolve to that ID. A session with several owners needs the stable ID. A closed thread can be read straight from the journal. Its history sent to another agent omits thoughts and tool output.

The engine keeps the creator, parent, outstanding reply and delivery progress with the chat. A new task stays out of the list until its agent takes the first message. At that point a handoff moves dependent threads and unread replies to their successor. A child waits one second after the last turn. Recording its answer and queuing the parent's message share a journal transaction. The engine saves before starting the parent. A retry applies only to a queued message the agent has yet to receive. A command in flight at disconnect is never replayed by the window.

## Feed

A single action opens directly. A longer run has one header, even across a page boundary. Its cached summary records counts by kind and the last unresolved failure. Only a later successful invocation of the very same saved command counts as a retry. The full command and result have separate scroll and copy controls. Selecting an answer or opening a step pauses following until a deliberate move to the bottom. The row under inspection holds its inset while a section or page changes above it.

`crates/feed`: `Blocks` cuts Markdown, `Rows` lays the items of a chat out in rows, `Feed` draws them.

- **A row is one block of Markdown**, or 12 lines of a long code block, or one step. Never a whole answer. Only what is near the screen is parsed and laid out.
- **A settled prefix and an open tail.** A block is settled once a complete line has begun another one after it; a closed code block at its closing line. A new word parses only what is not settled. A property test compares every step of 59 ways of cutting a text with one parse of the whole.
- **One change per event**: which rows were replaced and by how many. The list is never rebuilt.
- **What a row looks like is made once** (`view/prose.rs`): the Markdown with its links, the fence of a piece of code, the colours. A row that is drawn again takes them as they are.
- **A settled row inside a cached feed.** GPUI [G21 and G28](../../vendor/PATCHES.md) let the feed and its rows reuse drawings independently. When a frame reuses the whole feed, nested views must still address the new positions of text layouts, pointer targets, listeners and paint commands. Each drawing phase moves its own ranges, including deferred content. Font changes retire the previous text layouts. If prepaint is cancelled, only the drawings inside that attempt are rebuilt. Widget state and focus survive.
- **Colours of code** (`code.rs`) come from a lexer of our own that goes line by line without going back. What a piece leaves open – a comment, a text, a tag – is kept and starts the next one. Nothing is loaded for a language, and each 12-line piece is coloured before its first frame.
- **A path is a link once it is on the disk** (`places.rs`). The rows name the paths they see, a thread of the background looks for them, and only the rows that named one are made anew.
- **Pictures** (`prints.rs`) are read in the background and made as small as they are drawn: a screenshot of a large screen takes 2 MB, not 30. What is out of sight is kept up to 96 MB. A step shows the picture it made, also after another one took its name.
- **Following the end is an intent**: it ends when the person scrolls up and returns at the button or at the end itself.

Measured on 26.12.2026, MacBook Pro with 12 cores and 24 GB, release build, `cargo run --release -p feed --example cost -- --check`. Milliseconds of the main thread per frame with real text layout, without the graphics card:

| 5,000 turns of `talk` items | half | 95th | 99th | worst |
| --- | --- | --- | --- | --- |
| Scrolling up, 5,000 px a second | 1.0 | 2.7 | 3.3 | 3.4 |
| Six screens a frame | 4.1 | 4.8 | 5.1 | 5.1 |
| Scrolling while an answer streams below | 0.9 | 2.4 | 3.2 | 3.5 |
| Following an answer as it streams | 1.3 | 2.3 | 2.6 | 5.8 |
| The last tenth of one answer of 457 KB | 1.6 | 2.4 | 2.6 | 2.8 |
| The last tenth of a code block of 10,000 lines | 2.4 | 3.1 | 3.4 | 3.4 |

A chat of the last 200 items opens with its window in 14 ms. All 5,000 turns, every one scrolled through, are 93 MB over an empty window. An answer costs the same at its beginning and at its end. So the feed stays on GPUI's list and on `TextView`; no text layout of our own is needed.

**The font of code is a budget matter.** In Geist Mono, with or without its ligatures, the same frames take 4.6–7.6 ms: CoreText lays a line of it out several times slower than one of the system's SF Mono. So a Mac uses SF Mono, other systems Geist Mono; a font chosen in settings goes through the same check.

Not there yet, and how each is meant to be done:

| What | How |
| --- | --- |
| Words appear evenly | Text that arrived is let out over about 200 ms. Now it fades in as it comes, by `TextView` |
| A definition of a link below its use | When a definition settles, the rows that mention it are drawn with it |
| Selecting further than the screen | Text of rows that are not laid out comes from `Rows` |
| Very long tables | Rows of 40 lines under one header, as code |

## Window

`crates/desk`. Four layers, each tested apart from the next:

- `Desk` (`desk.rs`), pure: the list, the page on the screen, drafts, what was chosen for each agent, what a press of the round button means.
- `Model` (`model.rs`): hears the client, keeps the last eight conversations alive so that a switch back is instant, turns a wish into requests. All that outlives a restart of the window – the page, drafts, choices, folders – is in `window.json` of the app's home, written 400 ms after the last change.
- `Client::window` watches the visible conversations. The window sends `Unwatch` when a column disappears and requests a bounded `WatchFrom` at the cached offset when it returns. A new ticket retires requests for the earlier view. The keeper restores the visible subscriptions on reconnect. `Viewing` identifies the one conversation that owns input and private forms. For other clients it still suspends the remaining watches. A hidden feed or a completed job releases its clock.
- A pending page that loses to another click releases its watch immediately. A page sending or editing stays in memory. An edit keeps its target and attachments apart from any regular draft. An earlier refusal returns behind an edit already under the cursor. An ordinary refusal restores the original words before later typing.
- What the list draws is worked out without a window: `projects.rs` which projects there are, their order, letters and colours; `shape.rs` the look of the list with its seven ready ones and what each setting does; `list.rs` turns rows, projects, folds and the look into lines. `Drawn::order` is the order the keys go by, so they follow what is seen.
- `desk/index.rs` indexes the ordered chat rows by thread and, on demand, by agent and session. A change to one rank moves just that row and repairs the intervening positions. `side/prepared.rs` shares the project groups, marks, keyboard order and virtual row identities across scroll and hover frames. A title, a visible status message, a footer plan or an attached menu can change without regrouping. An unrelated context update reuses the GPUI scene, unless accessibility or a full window refresh needs it rebuilt.
- The views: `side.rs` the list, `find.rs` the search, `tune.rs` the look of the list, `sheet.rs` the keys, `composer.rs` the field with all that stands over it, `card.rs` what an agent asks, `menu.rs` the one menu that can be open.
- `composer/dock.rs` keeps a measured height per slot for the current conversation. GPUI lays out the child at its natural height inside the clipped slot. A new measurement starts from the height already on screen. The feed receives the remaining height in the same layout pass. A page switch or reduced motion clears these measurements. The slot holds no question data or click handlers after its content disappears.
- `Shell` (`shell.rs`): puts them together. The list and the feed are drawn again only for their own changes. The list is virtual with heights known beforehand: only lines on the screen are laid out.
- The commands and their two sets of defaults live in `keys.rs`. The standalone desk reads `keys.json` in its home. The integrated window combines the profile's sections with `native-keys.json`. Both files keep their order and disabled keys. A background task checks both file stamps once a second. A valid change replaces the range of GPUI bindings for the desk, terminals and panel mods. Input bindings and later additions survive. The sidebar, tips and open keyboard sheet read the same ordered map. The full list includes the terminal and focused panel bindings. Custom terminal sends show only their keys.
- Message shortcuts share that editor and file. The action names are `send`, `now`, `newline`, `stop`, `earlier-draft`, `later-draft`, `pageup`, `pagedown`, `first` and `last`. The window computes both sets of defaults once per reload and picks one for each project. For example `{"enter":null,"f9":"send"}` disables plain Enter and adds F9 only in the message field. A modal search field cannot send a draft. The recorder and file reader both reject an ordinary character as an extra message binding.
- The shell routes a split or a close to the visible terminal. An installed panel can own a key while focused. When the main terminal is split, its vertical movement keys stop at an edge of the split. A single pane passes them back to thread navigation. The same 250 ms repeat guard covers the top dialog, the side panel, a terminal pane and a thread.

A row of the list says how the last turn ended and whether the person has seen it. The window tells the engine `Seen` only while it is in front with that thread open, so the mark is one for all windows and the phone.

### Inbox and paired conversations

The inbox uses the same rows and virtual list as the sidebar. It includes children of collapsed parents, terminals, hidden projects and the remote host. Returning restores the previous layout, scroll state and visibility. Open it with Cmd/Ctrl+Shift+L, the sidebar or the palette.

Opening a conversation beside the current one keeps both subscriptions. Each feed owns its scroll and draft. A click, F6 or a file drop transfers the single active composer and panel target. Scrolling alone leaves focus where it was. A form survives switching only while the same question and turn are still open. Narrow windows temporarily show the active conversation. Neither this pairing nor the inbox replaces saved layout settings.

The first snapshot after a return can set a reading boundary at the start of new text. A cached feed keeps its existing text through a lost read. Retry in either column replaces only that watch. A change of input focus closes the prompt search in the previous column and keeps its feed live. A focused window suppresses notices for its visible conversations and their children. The main window handles notification delivery for all windows, including removing an earlier notice on focus.

The optional `Head.queue_paused` distinguishes a stopped queue from one waiting for the current turn. A final reply from a terminal cannot resume a refused send. The first queued message explains the current reason for waiting.

### File drafts in separate windows

Each thread window reads the profile to validate its repository group. The main window alone saves `window.json`. Its existing file drafts keep their format in `edits/`. A separate window stores its own edit there in an envelope with the thread ID, working folder and first opening time. The engine records the first opening time in the optional `original` field on reopen and when presenting an older terminal. The later `opened` time still distinguishes successive visits for ordering and alerts. A digest of the owner and full path names the file. The previous names, without the folder, require a matching project on recovery. The editor checks the owner and filename on recovery. Opening the same document in both windows keeps each text and its original disk version.

Closing an editor flushes pending drafts. Completion of a background save can retire only the submitted version. The restore and rewind dialogs check edits in open and closed windows. A conflict names the thread and path. Reopen that thread in its own window to save or discard the text.

A worker scans the private edit directory on startup. The list keeps a copy with only a file draft, whether the rows or the scan arrive first. A concurrent close still takes precedence. Quitting waits for the writers of closed editors too. Files, automatic cleanup of unsent copies and restores that affect files wait for that scan. On an I/O failure, Files offers a retry. The saved session identity remains available while the operation runs.

When the original thread is missing, Files lists its drafts in the original local project. Selecting a draft offers an explicit copy of the text and a confirmed discard, including when a file disappeared or became a directory or a binary file. A worker checks the source, path and revision again before removal. Discard acts only on the private draft.

Reopening an editor checks the result of a pending transfer. If removal has already committed it cannot show that old edit. If another edit is saved before the worker replies, its own reservation protects it even when the words match. A removal in progress delays only the choice for that file in its own window.

Keyboard focus and the accessibility tree follow the same list. From file search, Tab reaches Closed window drafts. Enter opens it and End chooses the last entry even when it was outside the visible range. The path, time with milliseconds and full window ID distinguish entries. Restore, Copy edits and Discard edits have separate focus targets. The confirmation starts on Cancel. A failed scan offers Try again.

Restore requires the same local path and a clean main editor with a complete text file. A worker stages the text and publishes a new private file without overwriting an existing one. The editor rechecks the offer and the target before accepting it. A later write invalidates a withdrawal even when its text is identical. A crash between publishing the target and retiring the source can leave two private copies. The project file changes only on Save. The source survives a failed write. A successful transfer retains the original disk version, so a change made outside the editor still requires a choice on save.

The window associates each saved message with its thread ID, working folder and first opening time. Another thread reusing that ID cannot inherit it. Older profiles recorded no owner. Thread IDs are random, so such a draft, in the main or a separate window, belongs to the thread with its ID until first matched.

For a copy before its first send, Close Window keeps the thread. Close Thread can remove it. Route that request through the main client so a disappearing window can still receive a reply. Only a successful reply clears the matching field in the requesting window. A disappearing row alone can mean that another client closed it. The optional row flag `temporary` uses the engine’s own check for a thread that would disappear on close. When it does, offer independent and parked drafts through an explicit exchange on New, scoped to the same project and agent.

### Beside the conversation

The panel (`panel.rs`) shows one checkout: that of the thread on the screen, or another worktree chosen in it. The bar over the window spans both, so a tab opens and closes at the same place.

- **Git is the engine's** (`crates/engine/src/repo.rs`): a window asks for the changes of a folder and then for the diffs that are open, each with the version it was told. A diff of a version that is here already is not asked for again. Reading takes no lock and writes no index.
- **A folder is followed only while a window looks at it** (`watch.rs`). The engine says that something moved, not what; the window reads anew once the last answer is here, so a build that writes a thousand files costs one read after another and never a queue.
- **A diff is made of lines once** (`diffs.rs`), with the colours of code and the changed words. Lines are broken by the width of a letter, so the heights of all are known without laying out text, and only those on the screen are drawn. 50 diffs in a row are one list.
- **What is read stays where it is** when rows above it come or change; a jump to a file is made again until the diffs above it are here.
- **A comment keeps the words it is about** (`notes.rs`). Its lines are found by them in the diff that is drawn and once more in the file before it is sent. Comments are in `window.json`, one that is only begun too.

- **The window reads and saves files itself** (`crates/papers`, `desk/src/files`), in the background, never on the thread that draws. The tree reads the folders that are open, anew when the engine says that something moved; the open file also every 1.5 s, since what lies outside the checkout or is ignored moves without a word. A file with the same size and time is not read again.
- **A save goes only over the text that was read** (`papers::save`): it is compared once more right before the new text takes the place of the old in one step. Which of two texts stays is the person's choice (`files/doc.rs`), and edits that are not saved are written to `edits` beside `window.json`, a file each.
- **A page of Markdown is the feed with other rows** (`feed::Sheet`, `feed/src/view/page.rs`). It is taken apart in the background; every part knows its lines in the source, so comments, links and pictures work in both views of a file.
- **Colours of a source are read forward** (`files/paint.rs`), 3,000 lines a step, and guessed from 200 lines above where nobody has read yet: a jump to the end of a long file waits for nothing.
- **A document is made into what the window can draw** (`papers::make`): a table, Markdown, pages, a picture or a sound. The last one stands until the newer is ready. What is written on the way (pictures out of a Word file, a specimen of a font) lies in `view` beside `window.json`, a folder for each version of a file, and goes a week after the last visit. Replacing a file or changing an unsaved notebook produces a separate version. One writer in this process prepares an output at a time. A temporary directory beside the output keeps the same name and suffix for converters, then a rename exposes the complete file. PDF pages keep their compressed BGRA pixels by page number and requested width. A damaged or missing cache entry can be drawn again.
- **Three previews at a time** (`papers::Slots`). GPUI shares the queue across windows. Waiting for a place releases the executor thread. Only the dedicated PDF raster workers wait synchronously. An external program gets 5 to 40 seconds. On Unix its process group ends together if a helper holds the output pipe. Optional duration probes can leave the time unknown.
- **A table is painted, not laid out** (`files/grid.rs`): only the cells on the screen are shaped, however many rows and columns there are. Its text is one piece of memory with the ends of the cells (`papers::Table`), and a CSV is read through once without being held.
- **The pages of a PDF are drawn by one thread of the document** (`papers::Pages`), told anew at each step of the scroll which pages are wanted. The window holds those on the screen and one on each side: a page takes some ten megabytes.
- **A live page is a view of the system** (`crates/web`, `desk/src/files/live.rs`): On macOS WebKit draws it in a process of its own, GPUI puts the view beneath its picture, so cards and menus lie over it. The window hears of it in events (title, link, question, failure) and answers; the page has no channel to the app and cannot find one. After GPUI removes a view and returns the keyboard, WebKit pauses its media. A hidden view closes after 15 minutes. The first one holds the window for 56 ms, the next for 24 (`cargo run --release -p desk --example living -- <folder> 4`), all of it inside WebKit. The window tests put a page that draws nothing in its place (`desk::Browser`); `crates/web/tests/page.rs` opens real ones in a window nobody sees.
- **Chromium on Linux and Windows** (`web/src/chromium`, `desk/src/files/live/screen.rs`). A browser starts for the first local preview. The worker shares it between tabs on the same window thread and closes the temporary profile when the last tab leaves. After a normal app quit, the window thread signals all remaining browser workers and waits up to four seconds in total for their pipes and private directories to close. That includes workers already shutting down while a new page opens. Tab and window switches never wait for this cleanup. Forced termination, a direct system exit on Windows or a shutdown timeout may leave a temporary directory on disk. Only inherited pipes cross the process boundary. Each tab has a fresh origin, an isolated event listener and a worker serving files from its granted folder. The video player can only read the selected movie. Requests for large video ranges receive up to 1 MiB at a time. HTML and other single resources are limited to 24 MiB. No server listens on a port.
- The worker serializes presses, combines adjacent motion and scrolls, and waits for GPUI to consume the previous image. It keeps at most one encoded successor. On parking a tab it pauses media, drops focus, stops the stream and freezes the document. An immediate return cancels a late freeze. An unresponsive renderer gets a retry on that tab after 20 seconds. Waiting for the person to answer a dialog or choose a file does not use this time. To test the installed browser, run `cargo test --locked -p web --lib --features chromium -- --include-ignored --test-threads=1` in a scratch home with FFmpeg on PATH.
- **A Mermaid diagram becomes an SVG on the disk and then a picture like any other** (`feed/src/drawings.rs`): in a conversation, on a page and as a file. Two are drawn at once, what takes over 8 seconds is given up, and the fence stays code until it is closed.
- **Answers about files are kept by their question**: each search runs on its own thread, so an older one may answer last.

What an agent asks gets an answer only after its card has stood for 350 ms: a press meant for what was there before gives no permission.

`tests/window` drives the window with keys and presses: with an engine played by the test, and with the real one and stand-ins, where the window closes and the engine crashes within one answer. `examples/shots.rs` takes pictures of it in both themes and languages without a screen.

## What of Herdr stays

| Part | Fate |
| --- | --- |
| Terminals: `src/terminal.rs`, `vt.rs`, `sprites.rs`, `links.rs`, `crates/ghostty-sys` | Stay. Beyond each other they need only the core, settings and keys |
| The core and its client: `hc.rs`, `core_bin.rs`, `remote_shell.rs`, `wsl.rs` | Stay |
| `keys.rs`, `settings.rs`, `place.rs`, `alert.rs`, `badge.rs`, `sound.rs`, `macos.rs`, icons, themes | Stay |
| `vendor/` with GPUI and gpui-kit | Stay, taken from upstream |
| `window.rs`, `mirror*.rs`, `defaults/mods`, `defaults/frame` | Native desk replaces the stock window in the experimental build |
| `mods.rs`, `layout*.rs`, `crates/herdr-shell` | Keep for separately installed panels |
| `telemetry.rs`, `feedback.rs` | Go: nothing leaves the computer |
| `update.rs` | Off: it would bring Herdr's builds. An update of our own is a later piece |

**The native window grows beside the old one**, as a program of its own, `herdr-native` in `crates/desk`, until it can do what the old one does. It has its own id, home and engine, so it never meets the ordinary Herdr, builds in seconds and is covered by `check-native`. In stage 5 the terminal, the core's client and the keys become crates that it uses. Herdr also hosts this same desk in `src/native.rs`. The branch in `main` runs before ordinary startup, CLI linking, updates or telemetry.

## Local agent profiles

The desktop asks the catalogue whether standard speed can override the default, context compaction accepts instructions, a provider has a native review command, or a single title helper has an eligible model list. Missing flags default to false. The engine still validates all choices. On Unix an agent process requests a nice value five units above its inherited one, at least +5 and at most +19, without promoting an already lower-priority process. This is best effort. Windows creates these jobs below normal priority.

The desktop writes a private `agent-<id>.json` for a supported agent only on Save. `Request::Agents` reloads it and invalidates the corresponding catalogue. The next launch supplies literal arguments, preserving spaces and quotes. The local process resolves environment mappings by **name** at launch. A profile stores no variable values. The configured executable is trusted with the variables it receives. When forwarding variables, suppress its raw startup errors in the journal. Ordinary responses still belong to the agent. A missing custom executable fails instead of silently selecting the stock one.

## Known tools

Wire 41 answers the Tools panel from the command and server lists already announced in this exact directory. Claude replaces its server list and Codex reports individual states. A late helper cannot overwrite a live report. Looking at names never starts an agent, probes a server or reads a configuration file. A status is the last one received. The list excludes descriptions, arguments, URLs, paths, errors and environment fields. It accepts short identifiers, rejects common key formats and caps the result at 128 servers and 512 commands per agent, 2,048 entries overall. The window pages in groups of 40, rejects replies after a directory change or disconnect and copies one selected identifier.

## ACP agents

The native engine advertises all sixteen profiles since wire version 14. Only Claude Code and Codex have local history readers and quota probes. The other fourteen use the ACP bridge. Selecting an ACP agent or a model asks a serial worker for that agent. The worker starts one helper in a private folder, caches the choices by model for the engine run and closes the process after 90 idle seconds. It sends no prompt. A client can omit the optional model in `Commands`. The journal keeps the model list and learned effort levels. The original settings come from a fresh session before configuration.

The foreground history search requests the current words every 2.5 seconds while open. The engine answers immediately from memory and refreshes the local Claude records at most once per 1.2 seconds and Codex at most once per five seconds. The two workers are independent. Refreshing a settled search keeps its results visible and its keyboard selection by thread or by provider and session. A click also refers to the rendered identity. Closing the search releases its timer. The command palette never starts one.

An explicit history search asks installed ACP providers for at most ten pages and 500 sessions each. It omits the private helper folder. After 2.5 seconds the window can use the previous result. A late reply updates the cache. Reading uses `session/load` with a separate transcript decoder. The helper declines every reverse call during a read. Only the live host can send a new prompt.

An edit must name at least one file. Every declared target in the tool call and permission request must be relative to the project or under its absolute path. The engine checks existing path components for links before allowing the edit once. Unknown targets and links need a person. This check decides how to answer an ACP request. It cannot constrain a provider that edits files on its own or prevent a later filesystem change. Requests for a plan and questions use the same cards as the primary agents. The bridge keeps the original request until the host records the answer.

The host applies the launch profile before spawning an agent. OpenCode needs a bounded version probe to choose its permission format. A prompt records its access policy with the request. The bridge checks both the originating session and the recorded policy for permission requests, including when it restores an unfinished turn from the host log. An access change requiring new environment variables takes effect after the turn by resuming the same session. Replay of a loaded history cannot append the same answer a second time.

If an agent cannot resume or an explicit response says the session is missing, the ACP bridge requests a new one without sending the old ID. On a successful open the engine records the ID change and prepares the same bounded history as for an agent switch. The first sent prompt consumes it. Login and quota errors, transport failures, an unknown reason or any failure after sending a prompt leave the request for the person to review.

## Temporary Mac preview

Run `scripts/preview-native` on macOS with the build toolchain on PATH. The last line names a signed, temporary app. Open it in Finder in that directory. The optional `--import <absolute profile path>` uses the preferences importer below. Install panel mods separately in the new profile.

Finder starts a small launcher that waits for the window. It checks the private directory and links for every agent before launching Herdr with a private home, engine, state folder and Core session. The agent host also checks the executable at every start, including the OpenCode version query. It runs the stand-in directly with the requested program name. These simulated conversations exercise the local protocols. They do not test provider authentication. The preview blocks login and installation actions. Terminals and installed mods still have normal local access.

## Temporary Mac trial with local agents

Run `scripts/try-native` on macOS with the build toolchain, `rsvg-convert` and `iconutil`. The optional `--import <absolute profile path>` copies preferences. Use `--import-projects <absolute profile path>` to include the project list. The script creates an ad hoc signed Herdr Native.app in a private temporary directory and prints its path. Keep the directory together. A failed build removes its own unfinished directory. A new build leaves every earlier trial alone, including closed ones. No component is installed in Applications or on the shell PATH. macOS can clear temporary storage. Use disposable work only.

The launcher's command is `Contents/MacOS/herdr-native` inside the bundle. Finder opens the window. The `--engine` option forwards arguments to the included CLI with the same private profile. Local CLI programs found during preparation are linked into a fresh home. Agent launches can use the network and incur charges. The trial never imports user accounts. Only the explicit snapshot option below reads conversations. This isolates profiles. It does not sandbox an application. A CLI may still use macOS services such as Keychain.

The trial sets `HERDR_NATIVE_DEFER_PROBES=1` on every launch, including after the first journal save. The first engine handshake uses the imported projects. Without an imported history, opening search can start history discovery. The first click on limits starts provider queries and regular refresh in that window. Typing in a new chat may start an agent.

To include a read-only history, use `scripts/try-native --import-sessions <absolute profile path>`. It includes preferences and projects. The launcher joins Kit’s chat and session lists by agent and session, honors manual names, pins and the selected chat, and reads only matching local Claude Code and Codex records from the launching user’s home. A source may be incomplete while its agent writes. The reader stops at the size seen on opening, skips malformed lines and lines above 32 MiB, and keeps only display messages and step names. A thread without a readable transcript still has a row. Do not share a trial directory. Ordinary message text can be sensitive.

The [Codex file name](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/rollout/src/rollout_file_name.rs#L38-L51) can contain both a thread ID and a rollout ID. Only the first identifies the conversation. The reader also checks the ID in session metadata. It looks for a unique match in the dated `sessions` folders and the flat [archive](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/thread-store/src/local/archive_thread.rs#L78-L97). A conflicting ID or a second file leaves the row without text. For [compressed files](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/rollout/src/compression.rs#L63-L69) the zstd decoder reads a stream with a 32 MiB window limit. A damaged stream or more than 256 MiB after decompression leaves the whole record out. This reader does not follow `history_base` references to other records.

Codex stores [older message events and newer display items](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/rollout/src/policy.rs#L151-L183). When a record contains both, the importer chooses displayed messages within each [turn](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/protocol/src/protocol.rs#L1593-L1605). For old records with no turn markers, a new visible user message starts another turn only when both sides of the previous exchange have visible content from their preferred source. An empty or filtered display item can suppress a duplicate without completing that exchange. An ID on a later display item alone cannot make fallback text visible. A [rollback](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/core/src/session/rollout_reconstruction.rs#L331-L334) removes the latest requested number of user turns, with their answers and steps. Removing a turn never promotes hidden model input to a visible message.

Preparation publishes a new private `kit-view` directory under the engine home while holding its startup lock. Only the window reads it. Each row has a fresh local ID and no resumable session or terminal. An ambiguous source ID never determines a parent or a transcript. Search uses only the saved rows. A separate `kit-view-imported` marker keeps search local even if the directory is lost or corrupted. Trials made before the marker can only be recognised while their directory entry still exists. Profile and transcript reads refuse redirected files and extra hard links. It reads a transcript and lays out its rows on a background executor only on opening that thread. The window remembers which threads the viewer closed, reopened or pinned. A new snapshot requires a new trial. Provider probes remain deferred on relaunch. New chats, project files, terminals and explicit limit queries retain their usual abilities.

The launcher gives panels a private `HERDR_KIT_STATE`. Task Kit looks for `agent/bin/kit` inside it. A link there resolves to this bundle's engine, which accepts the command directly. A panel gets the same `HERDR_NATIVE_HOME` and core session as the window. No copy of the kit engine is required. The panel installer does not import board data or sign in to a service.

The Skills tab requires a library in the trial home. For an empty test library, review `skl init --agents codex` in the trial's own terminal and repeat with `--apply` there.

Prepare the layout with an import or open the window once. With the window closed, add tools separately using `herdr-native --panel tasks`, `herdr-native --panel skills` and `herdr-native --panel knowledge` from the bundle. Append `off` to remove one tab. Each action invokes the corresponding locally installed program with this trial's app home. Reopen the window to load the modified layout. The regular Herdr profile and demo keep their own mods.

## Installed panels

The owner kept other programs’ mods on 26.12.2026. The engine, threads, list, composer and file views are Rust in both builds. A panel mod runs in Herdr’s own ShellRuntime, created on the first press of a panel button. Its code has Herdr’s normal mod permissions. Install only trusted programs.

To try the integrated window on Unix, build `cargo build -p engine --bins` and `cargo build -p herdr-app --features native`. Use a fresh private directory for each run. Set `HERDR_APP_HOME` to its `app` subdirectory, `HERDR_NATIVE_HOME` to its `state` subdirectory and `HC_SESSION` to a unique name starting with `native-` or `test-`. Keep these variables for the installers and the app.

- `target/debug/herdr-app --native --import <profile>` reads appearance, theme files, sidebar, panel sizes, the last agent, model choices, language and key preferences into an empty app home and exits. Its allowlist keeps the effective Kit layout colours and terminal font, applies an explicit clipboard write prohibition and preserves supported keyboard actions, including the built-in terminal editing sequences. The new layout has an empty panel slot and leaves the theme picker in control. The import leaves out conversations, credentials, permission grants, other terminal input sequences, executable code and mod storage. Run before the first launch. With no import, first launch creates the panel slot.
- `target/debug/herdr-app --native --import-projects <profile>` also requires a fresh absolute `HERDR_NATIVE_HOME`. The app imports the local project paths, respecting manual exclusions, pinned order, chosen folder, focus and per-project folds. It leaves out thread identifiers and recent-session history. The first engine start reads `first-projects.json` into the journal under the engine lock before reserving its generation. Subsequent starts use the journal. Both profiles point at the same project directories. Editing a file in either changes that file on disk.
- Tools install into this app home with their own commands. The layout has a `panel-body` slot in `layouts/kit.json`. The desk reads the installed blocks on startup and honors `kit.tab-<id>` in the layout’s key section. Removing the tool and restarting removes its button.
- `target/debug/herdr-app --native` starts the window. An installed tab gets `kit.here`, `kit.font` and the resolved Herdr palette. `kit.do` carries a file, words for the field, a thread ID or an agent request. The latter takes `{ask,tree}` in `row`. The native menu returns `{ask,agent,model,effort,worktree,at}` in `kit.given` only on confirmation. The panel can then run `kit new`. The four supported requests are listed in `kit.takes`. Only a newer timestamp is accepted. A panel can open a dialog of the same mod.
- `cargo test -p herdr-app --features native --bin herdr-app native::tests::` runs the mouse test in fresh child profiles for both themes. For a scratch app home with test mods already installed, run the single ignored test `native::tests::installed_panels_load_in_check_mode`. It loads each view with `checking()` set. That flag is advisory and does not sandbox a mod.

Desktop labels and text sent to the mobile companion share `phrases/src/lang/book.rs`. Each has both languages. Counts take two English forms and three Russian forms. A template substitutes once so that braces in a supplied name stay intact. The engine returns typed refusals. The window decides how to present them. The language check scans the native product sources for uses, stray Russian text and plain English child labels, and checks placeholder counts. It excludes tests, font specimens and alphabets. Installed panels still supply their own translations.

The system default follows the first preferred language. Under WSL a background request for the Windows UI culture has two seconds to answer. The Linux locale applies until then and remains the fallback if the host cannot answer. A manual selection takes precedence even if the answer comes late. Changes update open search fields and the command palette without replacing their selection or asking the engine for history.

The importer reads just the ru or en literal in the old kit’s generated locale file. It never evaluates or copies the file. The language selector in the list settings changes the window and the installed tab captions. The override HERDR_NATIVE_LANG takes precedence for tests. Wire 18 stores the language choice in the engine journal. A window offers its existing preference when it connects. The engine uses that value only if it has no record yet. `herdr-native-engine lang` reads the choice, and `lang en`, `lang ru` and `lang auto` set it. While the engine is running it commits before notifying all connected windows. Between runs the command takes the same exclusive lock. The window publishes the resolved language as `kit.language` for installed panels. It leaves each mod’s own files alone.

The send shortcut, single or continuous diff layout and Markdown preview each have a window default and an optional override per confirmed project root. A linked worktree uses its parent project. A remote or imported page has no local overrides. A project dialog cannot write after a project switch. All three values stay in the private profile, outside the checkout.

Settings edits the native keyboard override file. It inherits the host layout, normalizes shifted punctuation and can explicitly turn off a binding. Saving takes a short lock, checks the two inputs against the last read and writes a private replacement. An external edit requires a reload. The file watcher supplies the merged tab bindings to the host without writing the layout.

Installed tabs see their active ID in panel-body and the window activity flags. Layout shortcuts open and close a tab and appear in the shortcut sheet. With focus inside a tab, the bindings under its own mod name deliver commands only to its displayed copy through nextCommand(). A request to hide the panel returns to the desk.

## Appearance

Open the list settings and choose Window theme. The integrated window uses Herdr's theme loader for presets and theme files. A click on a swatch sets that half of the pair and switches to its appearance. System resumes following the desktop. The pair and the appearance are written to the private profile before updating the window, terminals and installed panels.

The gear and the app.settings binding open a centered settings overlay. The list button still opens the layout picker beside the list. Both use the same language and theme controls. Import accepts the global booleans kit.tree, kit.all and kit.preview and a numeric height kit.split in logical pixels. It skips worktree mappings, file selections and review comments.

## Window zoom

The integrated window reads zoom from its own settings.json and applies it to GPUI's content scale. The platform window stays the same size. G14 in vendor/PATCHES.md converts pointer events and viewport sizes to logical pixels and text input bounds back to platform coordinates. The terminal and installed tabs use a local scale of one to avoid applying zoom twice. Cmd or Ctrl with +, – and 0 changes the scale in tenths or resets it.

## Commands in the field

A command that the engine refuses belongs to the field that submitted it. Changing pages alone preserves the right to restore the command. An edit, a newer message or other text in that field takes precedence. The window never splices a command into a newer draft.

The field ranks local actions and the active agent's commands together. The key includes the prefix so a Codex skill named `$compact` can coexist with `/compact`. GPUI draws the visible rows only. A change to the query, catalogue, language or available actions invalidates the ranking. An arrow selection follows its name if a later result changes the order. The editor of code comments offers only skills and file names.

The ACP helper reads model options and global commands without opening a project. A session can replace that list for its own folder, including with an empty list. A later model query cannot overwrite it. A side question waits for confirmation of the copy before the window sends its text. Instructions for Claude compaction wait in the queue. Codex receives `thread/compact/start`. The journal tracks that request until its outcome takes the same ID, so a reconnect cannot add a second compaction or an extra user message.

## Clearing a conversation

Read-only Codex requests share one short-lived app-server. The engine submits only `thread/list`, `thread/read` and `account/rateLimits/read` through `engine::codex_reads`. A stalled read can delay an unsent job by 350 ms before a second worker takes it. The pool holds at most 64 waiting jobs and three processes. It retires a worker after 350 ms idle and never replays a request after losing its reply. A failed limit check keeps the last known plan. The active host of a chat still owns its commands and reviewers. It sends targeted interrupts and cleanup before unsubscribing. An acknowledged command stop can time out independently of a review running on the same thread.

For a local `/clear` or Codex `/new`, the window sends the observed turn, session and a unique request ID. The engine checks for another owner, queued or active work, and outstanding questions before cutting the history. It records the request ID with the cleared state, so a replay cannot clear a later answer. The agent, chosen access, name and pin survive. The next message opens a fresh session. Earlier sessions can still open independently from search.

When Claude announces a different session after /clear, the journal cuts the feed and drops its aliases, previous agent settings, saved transition and retelling. The same row keeps its pin, queued messages and their selected agents. Earlier session ids stay in a separate list to let the history reader include their SDK records. They no longer route a message to this row.

## Portable conversations

Like [bb](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/packages/templates/src/templates/bb-guide-thread-lifecycle.md#L130-L147), a person can move a conversation between installations. Native has its own file format. Pick an unused `.jsonl.gz` path. A single gzip member holds a UTF-8 JSON Lines header (`herdr-thread-v1`, title and count) and one speaker, time and text per message. The export excludes attachments, commands, reasoning, credentials from settings and session identifiers. The words themselves and the title can still disclose private information. The file is compressed and unencrypted.

A separate history ticket reads up to 200 events per page, 100,000 source events and 60 seconds. A disconnect cancels export. Both the compressed stream and the JSON Lines must fit in 8 MiB each. A copy has at most 20,000 messages of up to 128 KiB and 4,096 lines apiece. Extra fields, control or direction overrides, trailing data and non-regular files are rejected. The window stores up to 64 verified copies in its private `thread-views` directory. Only the title and time go into its index. The content ID covers speaker, time and words. Opening a copy checks them again. A repeated import opens the saved copy. Text stays plain with no file actions, remote loads or live session. The engine reserves these IDs against new, prepared, resumed and copied chats. A standalone import leaves ordinary history search available.

Closing a copy keeps its place in storage. Delete imported copy is available for a locally imported entry and requires confirmation. It checks the complete stored record, the saved index, the private directory and file identity again. Windows removes the opened file by handle. Unix checks its inode and metadata relative to the open directory before unlinking it there. A replacement, hard link, changed contents or unwriteable profile blocks the operation. Removing a copy frees one import slot. A Kit snapshot, exported file and live agent remain separate.

## Handoff and history search

For a requested brief, the next instruction must be blank. A terminal session with a known ID can hand off its recorded context directly. Only the original chat agent can prepare a brief. When that agent has failed, the engine starts the replacement with the reason and up to 16,000 Unicode characters from the visible conversation. It reads a growing suffix to avoid formatting the whole journal for a short excerpt. An accepted successor names the source row. Following it requires the original thread to remain on screen.

The search window shows at most 60 threads at once. It filters open threads and recent history locally. Two letters and 220 ms of quiet trigger a full search. Refreshing the list preserves the selected session by ID. Opening the window alone does not start ACP programs. A search can finish after 2.5 seconds while its worker continues. The next query can use a late result. Cache a successful list for a minute and retain it during refreshes for up to an hour. A timeout does not renew the lifetime of those entries. Local open and closed threads stay searchable independently.

The palette also searches the person's own messages in the local journal. A cancellable worker reads open and closed chats. It returns up to 60 previews of 200 characters. Fetch the full text only for a chosen result, bound to the source revision, request and current draft. After reconnect, repeat the search but never the insertion.

## Manual plan resets

The sidebar and Limits use the same plan readings. The menu shows the percentage left, time to reset and exact local time on hover. Each agent has its own seven-day scale. The optional switch at 0% schedules a read only. The Claude button opens the provider’s usage page. Only the Codex control has a confirmation in this window. Cancel has initial focus.

Wire 54 adds an optional reset summary to `Plan` and the desktop request `UseReset`. For compatibility with that release a balance without identity uses a separate `unverified` flag and carries no offer. No summary means that this server supplied no count. Zero is a reported balance. The [Codex app-server protocol](https://learn.chatgpt.com/docs/app-server) defines `availableCount` as the balance. Credit details may be incomplete. Use the earliest known expiry among available credits only. The UI receives no account ID, credit ID or retry key.

The installed Claude and Codex bridges advertise distinct actions. The desktop validates the capability and agent together. If the action disappears, an open confirmation closes. The engine can give a connected desktop a fresh Codex offer after a successful reading. It never saves the offer. An update, a profile change or an accepted confirmation clears all offers. A reading can expire on a plan boundary, at a credit expiry or after four minutes. The engine saves the pending attempt in the journal and starts a dedicated app-server. It reads limits again on the same connection used for `account/rateLimitResetCredit/consume`. The current and saved launch profile, plan windows, count, expiry and any supplied account and available credit IDs must agree with the confirmed reading. A count alone cannot identify an account. Show the balance without a confirmation action unless the server supplies an account ID or at least one available credit ID.

A UUID identifies the attempt. The service chooses the credit. After a response, refresh by reading the provider’s figures. A late balance never earns another offer from that result. Distinguish `reset`, `alreadyRedeemed`, `nothingToReset` and `noCredit`. A lost reply or a crash leaves the outcome unknown. The desktop client never replays this write. A subsequent manual retry reuses the saved UUID and checks the owner digest, which covers the profile, records directory and account ID when present. Without an account ID, at least one digest of an available credit must still match. If neither check is possible, keep the outcome unknown and withhold the action. An explicit account or profile change between a retry offer and its confirmation stops the write. The stand-in tests cover this case and simultaneous confirmations from two windows.

## Work and plan limits

A weekly usage request names the local midnight boundaries, including 23- and 25-hour days. The engine allows one scan at a time and shares its result for a minute across windows with the same dates. A completed turn or changed plan invalidates the result. A disconnected window leaves the queue. The desktop keeps the previous numbers visible on refresh and shows the reason for an error beside the affected provider.

The limits menu shares the engine's settings between windows. The sleep preference, memory threshold and concurrent turn limit persist. On macOS an IOKit assertion prevents idle system sleep while an agent or background task works. It allows display sleep and drops while waiting on a question.

The optional [bb-style concurrency limit](https://github.com/get-bb/bb/blob/bc862557ef913f1545900763de0d9d9cea38cc85/plugins/concurrency-limit/PLUGIN_OVERVIEW.md#L1-L13) starts out unlimited. Choose Auto for the available logical processors, a fixed number, or Pause to stop new turns. Each engine reserves a place before the first provider call, including an agent whose process is already warm. A smaller limit allows active turns to finish. Question replies, steering, reading a goal and Stop remain available. A waiting message can be edited, cancelled or combined with others. The engine saves the order across a restart and removes a ticket on close. It checks delayed files and records the review baseline after the wait.

Memory warnings are off by default. When enabled on macOS or Linux, sample the RSS of commands under a known agent every five seconds. Show only a name, chat and amount. Stopping one command needs confirmation against a fresh token. Check process start, owner, session, ancestry, executable and threshold again. Ask only that process to exit with SIGTERM via an audit token or pidfd. The process may decline. Never kill a process group on this path.

Windows uses the working set of children in a local agent job. Recheck the process object, owner SID, job, creation time and threshold when the person confirms. Only at that point request termination rights for the same object. Windows stops that one command immediately. The agent itself is excluded. No such controls are available for WSL or for a recovered Windows host without its original startup pipe.

An interrupted turn can offer one continuation if the agent supplied a future limit reset. Recheck the exact interruption, profile, folder and queue before sending a short continuation in the same chat. No other error, plan estimate or subsequent limit authorizes it. Cancelling, closing the chat, changing the turn or profile or restarting the engine discards the choice. Never replay a settings write, stop request or continuation request across a disconnect.

## List updates and reconnects

### Confirming a desktop action

A call number identifies a reply only for that connection. Wire 55 gives a desktop submission a second identifier with a random nonce and its time of issue. The window waits for a compatible engine before writing a send, answer, edit, queue change, copy or chat command. Actions such as file answers that require a live connection still fail immediately if it is missing. Even a failed write could have reached the engine. From that point the client keeps only a request for the result. A reconnect or ten seconds of silence makes it ask with the same mark and a new call number. Each probe remains valid for the life of the connection or until a result or the deadline settles the action. A quiet window with no action pending does no polling. The minute runs from submission, including time spent waiting for a connection.

The engine records the result and the change together in its private journal. This includes writes during the completion of a history read. The result holds no message, path or account name. A negative answer closes that mark before the window can try again. A delayed request, including one still checking its folder or reading history, must check the mark again. A change to the queue, the same answer from another window or a later reuse of a chat ID proves nothing about the original action.

The engine admits a new mark for one minute and answers from saved results for two. It retains at most 4,096 results. Discarded results leave a time boundary. A result beyond that boundary cannot be inferred from absence. An unconfirmed submission asks the person to check before trying again. The window keeps its random mark in memory. The phone, agent and command protocols use their existing calls.

Wire 57 gives every opening a number within the current engine generation. A [close](../../crates/talk/src/wire.rs) carries both numbers, the row’s copy flag and the intended action. Before the first row arrives, only the original connection can identify a creation by its call number. Undo and restart invalidate that proof. Stopping work still requires the exact turn. The engine can retire an unused copy only if it remains unsent and no other client sees or watches it.

A context menu retains the opening that supplied the command. Pressing the close button also captures the opening before release. A new opening cancels the gesture, even when both changes arrive in one update. The journal commits the close and its receipt together. After a disconnect, the window asks for the outcome of that one action. If another client already closed the thread, the refusal preserves this window’s text. A confirmed close can discard only the draft version the person actually closed. Retyping identical text gives it a new identity. A confirmed close retires only its own watch. A later watch on the same thread survives. The older direct close requests remain available to clients that do not manage desktop drafts.

Wire 56 assigns a new ID each time a question appears. Only the current run holds the mapping to the agent’s ID. A parent card and a remote watch see the same question ID as the local desktop. The engine saves the mapping with the run, including when a surviving agent was started by an earlier version. Withdrawing one question invalidates its ID while its siblings remain valid. A replacement gets a fresh ID even with the same text and the same agent request number.

Wire 58 extends that check to the destination of Send, Pass, Schedule, Rewrite and Rename, and to the source of Copy. This includes the title drawn from a side question. A desktop `WindowCall` carries a `target_opening`. Before the first public row, the generation and the exact creation call on that same connection identify the destination. A placeholder, a name, an agent or a folder cannot establish it. Check before any implicit reopen, and check again after a wait for a folder or an earlier page. A changed destination yields a recorded refusal. Direct callers can still ask to send by ID.

An accepted, marked New or Copy sends a private `Created` notice with the request number, opening and original creation time before the positive reply. A receipt can recover the same proof with its own call number. Keep this evidence only in the current engine, within the same count and lifetime as the receipts. Other windows see no operation mark. Public rows may arrive first. Hold them apart from the provisional draft until the window learns the result. Across an engine restart the receipt still records success or refusal, but it can no longer identify an opening. Without a saved owner, recover uncertain text by hand in New with the original project and agent.

An answer belongs to one run and one exact question. The journal keeps a pending choice with that host’s cursor until the host numbers the write. Replay waits for complete writes still waiting in the host, so the engine can see what has already gone out before it sends any pending choice. A changed question with the same number gets no earlier answer. A file selection is an exception. A receipt for the file answer starts as uncertain and becomes a success only with the host’s numbered write. Only the question ID and the submission mark survive a crash before that write. The window reports an unknown outcome and the person must select files again if the question is still open.

A window awaiting its first page tracks a Watch separately from the reply acknowledging the request. The page carries the call number. After ten seconds of silence the person can retry. A page from a superseded request cannot replace the current one. The first connection and automatic reconnections reuse the original call number. A deliberate retry gets a new number. A refusal of the previous request no longer produces a warning after a successful retry. A retired page also cannot change the point the client will resume from on its next connection.

If the engine cannot confirm that it took an entry out of the queue, the window offers that draft in its original thread. A separate window saves the entry before it asks and offers it the same way if it closed before the reply. A refused command keeps a separate warning even after more typing. After an uncertain first send the window reconciles the thread with the engine’s list. A deliberate retry uses the existing thread if it was created and asks for a fresh one if it was not. When a different draft, folder or agent occupies the new thread page, the first message and its attachments stay apart for the original recipient. A draft that has never been sent follows the selected recipient on the new thread page.

Several sends can overlap the first confirmation of creation. An acknowledgement between two sends leaves their return order intact as long as the first send is pending. The window saves those drafts with their recipient in send order. A successful receipt removes that draft. Once all the sends in the group have settled, refused words for each recipient return together in submission order, ahead of any later typing. On restart, the window has no call numbers to replay. It waits for the first full list to decide where to offer the remaining drafts for manual review. A prepared agent can answer a Watch before a thread exists. Even a confirmed thread can disappear when the engine restarts before any message reaches it. A refused first draft keeps its folder and agent in the field and while parked. If the empty thread disappears, the person can recover it on the new thread page with the same recipient. The separate window also keeps the group, the original thread and the recipient across a close between replies. Another thread under the same ID cannot inherit the draft. A confirmed Close Thread ends this recovery for the sender who requested it. A copy can disappear before its first receipt too. Keep its missing or failed submissions separate from queue edits and from the next agent chosen in the window. A side question can name its copy and send the question only after proof of that exact creation. If proof is missing the words stay available at the source. Older drafts already missing the first-send marker stay in place because they could also belong to a closed thread.

### Subscriptions and startup

Wire 22 distinguishes an expired ACP question from a question answered elsewhere. A request to stop one ACP job is refused even when an old window still offers the command. The permission scope of a Codex MCP card is checked again by the bridge on reply, including after reload.

Wire 23 sends StartFailed only to the client that requested speculative startup. The message carries the draft ID and the usual localizable problem. The window checks the draft, folder, agent and settings. The process can answer initialize while the person types. Codex and ACP create no thread until promotion. A disconnected window keeps the text and does not enqueue a new send.

Host startup has an eight-second bound while the run still proves no write was possible. A replacement engine can abandon such a listener and start over once. Once the host reports readiness, the engine saves that transition before writing. Protocol setup then has its own limits. Codex gets 10 seconds for initialize and 60 for opening a session, ACP gets 45 and 90. The clock starts at the numbered outgoing line, survives replay and ignores unrelated output. A failed Codex greeting pauses new Codex starts in that engine for 20 seconds. A live turn or an outstanding question has no setup deadline.


The main terminal runs the sibling engine’s `worktree [base]` command in the selected folder off the UI thread when a separate checkout was requested. The engine returns the path as JSON and Herdr Core starts the login shell there. A CLI terminal creates the checkout inside its own launcher. Both paths use the same Git implementation. The destination follows `HERDR_KIT_WORKTREES`, then an existing `~/Worktrees`, then the private worktrees directory. The base is the branch shown when the person asks for a new checkout. A subsequent launch stays in the original folder until the person asks for another worktree.

Wire 21 numbers each list packet with a journal generation and a sequence. Startup reserves one generation under the engine lock. Each frame or earlier save sends the changed rows together. The window records a floor at the initial snapshot and a last revision per changed or removed chat. An older batch can still update unrelated rows. Reject stale entries before updating sounds, project occupancy or the selected thread.

Wire 33 lets a window recover a missing selection. The keeper signals a lost connection before retrying and rejects packets from earlier sockets. Only a fresh connection after that signal may reset the revision floor for a rebuilt journal. A complete list without the selected thread can trigger `Recover`. The engine checks its journal, including closed entries, before reusing a matching session or creating a new row under a new ID. The client moves the draft on confirmation. When the destination already has words for another agent it keeps those separate. A later selection keeps focus. No agent starts on recovery.

An ordinary `Close` checks the current state before touching children. A second press on a working thread sends `StopAndClose` for the turn that displayed the warning. A refused close returns the current row. A restored blank thread is hidden but remains addressable in case a client already got the acknowledgement for `New` and is still sending the first message.

The client remembers the start of each watched range. After a disconnect `WatchFrom` can include 800 items before the usual tail. Equal item IDs and timestamps at the same positions allow the feed to retain its entity, folded state and scroll anchor. Compare metadata and original text separately because the layout stores text outside the item. On an incompatible range a remembered ID, timestamp, piece and pixel offset can recover the same message in one independent read. A missing message or an older engine falls back to the live view. Cache eviction skips requests that still need their draft or answer. After eight live feeds, each window can keep up to 128 earlier reading positions in memory. A position records chat, agent, session, opening time, message identity, row part and offset. Each set of identifiers and each message ID is limited to 4 KiB. No widget, subscription, transcript or selection survives eviction. A fresh watch consumes the position only for the same session. It can ask for one missing page. A new watch replaces that request and keeps the location. A wheel gesture, keyboard navigation or send takes precedence over a delayed reply. Closing a chat forgets the position.

## Following the profile palette

The integrated shell watches its profile directory and the themes and layouts directories for saves and replacements. Debounce for 100 ms and read the complete palette off the window thread. Ignore stale reads, incomplete JSON and unchanged colours. Install only the new palette and theme preferences. The normal window colour change sends the phone update. Closing the shell drops its watcher.

## Changes by turn

The engine records the checkout before handing a prompt to its agent and once more at the end of the turn. The journal keeps a capture ID across a restart. A separate worker serializes scans. A failed scan or a five-second wait leaves an incomplete turn and lets the prompt proceed. Overlapping work in one checkout remains viewable but cannot be restored.

Each checkout has a private SQLite file under `turns/` in the engine home. It stores content by hash, with a ceiling of 131,072 database pages. Keep the latest 200 ordinary finished turns per chat and preserve undo information. Read tracked and non-ignored untracked files without changing Git. A scan accepts up to 25,000 paths and 256 MiB of new data. Limit stored files to 8 MiB each and text diffs to 512 KiB. Never follow a symlink to save or replace a file.

Changes requests comparisons on demand. Search asks for four files at a time, pauses after a hundred and holds up to 4,096 matching locations. A viewed mark includes the comparison and the file version. A reply for a previous selection cannot replace a newer diff or authorize a write.

A restore or undo preview compares every path, checkout, branch and HEAD against the expected side. A one-use confirmation belongs to that connection and expires after a minute. The window also checks unsaved editor buffers. The writer stages files beside their destination, records progress, rechecks the originals and uses moves that refuse to overwrite a new arrival. A crash can leave a partly applied set. Recovery uses the recorded names and file contents to complete or report a conflict. Neither operation rewrites the conversation, commits or index.

## Asking for a review

Changes prepares a draft for the current agent, folder and conversation. An agent in a shared parent cannot review a member by its relative paths. Check the exact checkout both when offering the action and at the click. An existing draft, a pending agent switch, a snapshot or a different checkout stops insertion. An unresolved file in Files can also prepare a question about its index stages while its editor is clean. The person sees the exact prompt before sending.

Codex accepts the exact commands `/review`, `/review --base main` and `/review --commit <full hash>` through [review/start](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/src/protocol/v2/review.rs#L17-L61). The inline turn carries the local receipt id in its request id and reports the result when it leaves review mode. Another message waits for that turn. Additional words, files or handoff context keep the ordinary input. The request names a live Git target, so the agent sees its state when the review runs.

Other agents and mixed comparisons get instructions with quoted paths. A saved turn includes patches from that turn, four requests for files per batch, at most 32 KiB of excerpts in total. The optional reading guide uses up to 96 numbered files and 24 KiB of names. The tag covers the checkout, base, order, scope and exact versions. On explicit request the window looks in recent answers for the tag after a matching prompt. Only unique in-range numbers and short explanations are accepted. Omitted files follow in their original order. Navigation works on the current comparison and never opens a path supplied in a reply. This is a suggested order, with no change to the saved file order or the viewed marks.

## Project actions and archived checkouts

A named action belongs to the local project in the private window settings. The confirmation shows the target, literal paths and the command. No repository file supplies commands. A background copy stages the requested entries, rejects links and publishes each path without replacement. A collision stops the remaining work, including the command. Previously published entries stay in place. The main terminal passes the approved script as one argument to the target shell.

Archiving locks a linked worktree in Git and moves the whole directory into a private sibling on the same volume. For a nested tree that sibling is outside the main project. A private record in `saved-worktrees/` precedes the move. The engine filters the reserved branch and checkout from suggestions. Restore compares the original parent, project, checkout, Git administration directory, HEAD, branch, lock and index with the saved identities before moving anything back. A collision keeps both sides, even if the other directory is empty. Restart recovery can finish an interrupted move. The guard checks the engine and live Core sessions. It cannot detect arbitrary unrelated processes in the directory.

## Following folders

Wire 40 reads the three unmerged index stages only when the person opens conflict resolution. Their exact identities are part of the working version. The worker limits each regular UTF-8 blob to 512 KiB, uses literal paths, suppresses lazy fetching and rereads the stage list before replying. An absent version is different from an empty file. The editor follows the caret or previous and next controls. It understands Git's configured marker size and an optional common base. Malformed or nested markers, more than 2,048 blocks or working text above 2 MiB leave editing manual. Choosing a side changes one block of the current draft. Save still checks for a concurrent edit and never stages a file.

Wire 35 distinguishes a missing folder from a failed access check. Two workers check folders before accepting a new conversation, message or handoff. The engine can keep serving other clients during a network or WSL lookup. After three seconds it reports an unavailable directory. It checks the destination again before committing the request. History stays readable even when its project is gone. If creation and the first send both fail the window restores the draft once.

Wire 34 distinguishes a Git type change (T) from an edit (M). On disk, unresolved index stages override the comparison with HEAD until the path is staged, even if the file already matches HEAD. A single tagged listing gives both untracked files and unresolved stages. A read, including optional base probes and parallel commands, shares one 30-second deadline. Git receives no terminal input. On Unix each command gets its own process group so that a timed-out helper cannot keep the output pipes open.

Each process keeps the project, checkout and Git directory of a folder together for up to a minute. Readers share an in-progress walk by folder. A failed walk can be retried immediately. A change to a watched .git entry invalidates the engine's answers for that subtree. Branch names always come from the checkout's own HEAD.

A thread on screen with the panel closed gets one request to prepare the listing and the top of its tree after 300 ms. A window in the background drops its folder subscription and pauses file refreshes and pending searches. On return it keeps edits and selection, rereads the open file and asks for current changes.

The engine shares a subscription between windows following the same folder. A worker creates and drops the recursive watcher. It asks for one refresh on registration to cover changes since the panel opened. Its wake-up queue holds one signal. A burst needs only one reread. When the last client leaves, cancellation wakes the worker. A registration still in progress can finish without holding up the engine.

Each of the three scrolling lists in Files and Changes has a timer for hover. A second wheel stroke extends it. Clicks, dragging and accessibility actions work throughout. The engine tells diffs in batches of twelve. Untracked files under 512 KiB share a line count by version across workers. Check the opened file before reading and again at the end. On Unix include both the inode and status change time in versions. Count a symbolic link by the link text that Git would add.

The file panel retains up to 24 trees in order of last use. Each directory in a batch accepts only its most recent request number. A late reply cannot bring back an evicted tree or clear a different folder's error or loading state. Reopening the panel rereads the root even when a watcher is unavailable. The Changes panel retains the previous listing until the new one arrives. Twenty-four checkouts keep their file lists. Only the six most recently opened ones keep rendered sections, diffs, folds and the selected file.

## Motion in lists and replies

The prompt, live-session banner, pending agent, tray and field error have independent layout slots. Each measures the live control at full height. Only a closing slot uses GPUI patch G17. It remembers a range in the previous scene and repaints within the shrinking bounds, without hitboxes or callbacks. A scale change, a skipped frame, another chat or reduced motion discards it. There is no snapshot bitmap. The source must use ordinary controls and text. Native views, surfaces and vector paths do not replay.

The two halves of the sidebar track their own virtual indices. A contiguous insertion or removal changes the height of the affected run for 190 ms. Stable thread and folder IDs survive shifts in the underlying arrays. Only visible thread rows need a copy of their display fields to draw after removal. Leaving rows have a pointer shield that allows scrolling. The list reports the same clipped heights for scrolling, painting and hit testing. Reversal starts at the current height. A change of list style or project filter resets the transition.

In the feed, a live item has its absolute position and a paragraph also has its starting byte. Each gets one start time. The fade takes 130 ms for a message or step and 420 ms for prose. The feed keeps at most 64 recent starts between updates. Scrolling away, returning to the thread or reconciling a snapshot clears them. The same Markdown renderer supplies the sizes throughout. Selection backgrounds in the settings, model picker and file toolbar use the measured positions of their controls. The hit targets stay fixed. All three paths respect reduced motion.

## Long turns and slow windows

Expanded turns and groups contribute individual rows to the same virtual list. The feed records the item, piece and pixel offset before inserting older items. If the new group boundaries hide that piece, it opens the path to the item again. A question arriving above an existing answer changes its turn while retaining the answer as the anchor. A request to reveal a search result opens the group and the specific matching part.

A connection watching just the list combines changed rows for at most 60 ms from the first row. Watching that particular chat, an approval, a removal, an event or another reply ends the wait, so the 33 ms live stream keeps its own cadence. With `cargo test --locked -p engine --test whole -- twelve_streaming_chats_send_only_changed_rows_to_another_window --nocapture --test-threads=1` on the M4 Pro, three debug runs during development delivered 43, 47 and 44 updates to the other window before this change and 5, 5 and 5 after. Each run drove twelve simultaneous chats with 64 fragments apiece.

A local writer with at least 32 KiB queued behind the current state message combines up to 512 messages or 2 MiB. This work runs on that connection's writer thread. A pending catalogue entry, project list, usage report, language, terminal generation or folder notification can be replaced in place by the newest for that key. Full snapshots replace waiting edits for their chat. Cuts remove changes at and after the cut, replacements discard earlier additions at the same place, and subsequent words append. The writer emits the latest rows after the feed updates. A reply, removal, history page or user event ends a batch. The existing limit for disconnecting a stalled client still applies.

## Reading and writing options

The composer can decorate Markdown in place. After 55 ms of quiet time the parser works off the main thread on up to 32 KiB and returns at most 256 decorations. Editing, switching drafts and IME composition invalidate earlier results. Reference spans and the source sent to the agent stay unchanged.

A second preference keeps the first visible part of a long final answer after a turn ends. It applies only if the reader was following the live answer. It finds the first final paragraph or the first piece of a long table or code block across folded steps. A manual scroll, an empty continuation or reattaching a view cannot trigger the jump.

## Annotating a picture

The pencil opens a frozen copy of an attached picture of up to 24 megapixels and 64 MiB. The user can draw arrows and boxes, undo a mark and accept a new PNG. The preview and encoder use the same bytes. Only the matching attachment and its live tokens in this draft are replaced. A stale asynchronous save discards its temporary file.

A button asks the system for a single window. macOS uses the interactive window picker. Linux requires version 3 of the Screenshot portal with the Window target. The regular preview follows the selection. Windows requests WindowSnip from the Snipping Tool and waits for an explicit paste by the person. No background clipboard watcher runs.

## References in a draft

A reference is an inline token over a byte range of ordinary text. The window keeps the span and target with the draft and discards a span that no longer matches. The agent sees the words and attached paths only. A thread reference carries its ID. Recheck the opened thread before accepting a selection from the picker. A reference to a review note leaves its send checkbox alone.

The terminal panel offers a quote while text is selected. On a click, check the selected pane and draft again. Quote short text in place and use the existing large paste path for a long selection. An undo, redo or restored draft derives its attachment from the live token. Never infer an attachment from similar text typed by hand. A long paste removes only the selection. References outside it move with the surrounding text. Replacing a reference with exactly the same characters still removes the reference. Other files attached in the tray remain there.

The explicit draft slot is separate from the current input. Match the chat ID, working folder and recipient before offering a swap. A parked draft keeps an unstarted copy alive. Parking or swapping a draft ends the pending insertions for that version. A late picture, file selection or terminal quote cannot follow it across a swap, even a swap back. More typing in the same draft keeps its destination. The selection includes its direction and must still fit the saved UTF-8 string before restoration. The default Enter binding stays in effect unless the active window prefers a modifier. With the modifier enabled, use Enter to choose an open suggestion or to add a line, Command/Ctrl+Enter to send, and Command/Ctrl+Shift+Enter to steer the running turn.

## Delivering a queued message

The window keeps the editable draft separate from the text with comments that goes over the wire. Pending comment IDs belong to one request and stay out of subsequent messages. Only the matching receipt stamps them as sent. Editing a comment detaches it from the old request. A form holds the comments of intermediate questions until it submits one combined answer.

A diff indexes only its visible hunk lines. A large starting line number does not set the size of the index. Before sending or copying comments, a GPUI worker opens each distinct regular file under 16 MiB once and uses the file viewer's text decoder. The window waits asynchronously for at most 400 ms and keeps the original numbers on timeout. A missing quote in a readable file gets a warning. A deleted line keeps its old number. Before dispatch, `composer/comments.rs` checks the same action, chat, folder, agent, settings, question and step, draft and pending comments. Another press while locating cannot duplicate the send. One timer per model with sent cards expires the oldest reminders. A card with a saved edit stays until the edit ends.

Wire 20 includes a map of queued IDs to the intended agent for messages that change agents. The window sends one `Deliver` with the ID, turn and expected recipient. The engine checks those values and uses the stored message. For an interrupting switch it journals the selection and waits for that turn to finish before promoting the message. An explicit stop cancels the promotion. An ordinary message can join the turn under the existing compaction and delivery rules. The first working row uses the same turn number before and after the host acknowledges the initial write.

Wire 30 carries the queued agent's settings. A pencil press asks for that message and agent with a unique ticket. The engine saves the last 32 successful ticket and message pairs with the queue. Reconnecting with the same ticket confirms a completed edit. A different window receives a refusal. Only confirmation inserts the text and files, in the thread of the original request. A draft started for a different agent while waiting stays separate. The returned draft has a pencil and a remove button and survives a restart of the window.

An ACP session may advertise steering during initialization. In that case the window offers immediate delivery for ordinary messages while the agent works. An outstanding request has its own ID and a deadline 20 seconds after the recorded write. The bridge reads recorded replies before checking the deadline on reconnect. A successful answer can end a turn before this receipt arrives. The engine waits for both before retiring the host or starting the next prompt. An injection belongs to the same turn. A refusal or a request for a separate prompt returns the message to the queue. Stop and failure hold even the other urgent messages.

Codex has 60 seconds to confirm a turn start or manual compaction. A turn notification, a matching user item, a question or response content from the same thread can confirm delivery first. Replay drains before the deadline is checked. An unconfirmed start ends the host and holds the queue. A lost steering reply marks only that message uncertain. Other RPCs can expire without blocking an agent switch. An accepted turn can run indefinitely.

## Incremental agent steps

Command and output keep independent expansion, scroll and copy controls. Over 4,096 bytes or 160 lines, each starts with an excerpt from both ends. The inner GPUI list addresses 384-byte windows in the original item and prefers whole line boundaries. A long line splits at a UTF-8 boundary. Search opens the containing block. Consecutive literal parts from this same item and version can read the original bytes between selections on copy (vendor B42), including an empty gap inside a long line. Other text keeps normal paragraph separators.

The ACP adapter joins updates by call ID inside the prompt. Structured fields, tool names, display titles and streamed arguments can arrive separately. A step keeps its ID while it gains an action, result, changed lines or pictures. The internal `StepUpdate` event updates a step already in the conversation, including after the first end time. The engine stores returned pictures before passing the event to the conversation. The wire continues to carry ordinary changed items.

After completion the adapter keeps only the action identity, command or path, short title and outcome. Late output can address that step until the next prompt. Permissions ignore completed calls. A filename inferred from text may appear in a title but cannot authorize a write. Automatic edit approval still checks every structured destination and the project boundary.

## Visibility of saved turns

The engine collects the affected item positions before a transaction. It commits the journal before publishing a state transition or any new or withdrawn permission, including a second question while the thread is already blocked. A concurrent Watch flushes such a pending write before it sends its initial snapshot. Text deltas still stream at the frame cadence and share periodic journal writes. A host keeps unacknowledged lines until the commit succeeds.

The first read of a Claude file starts at most 24 MiB from its end. Check the preceding byte and skip only the partial record. The original size, device, inode and byte offset of the first whole record go into the journal with that page. Record replacement, truncation or a lost line boundary stops a later read. Appends after the original end stay with the live part.

For an earlier page, search, copy, handoff, rewrite or terminal transfer, one reader per chat replays the original file off the engine thread. It reads through the original last page to recover results of earlier steps and respect rewinds across the cut. Only events before that page, including its leading step completions, join the live conversation. Keep live item IDs and the turn counter. Wire 27 tells each watcher how many places to shift before the first reply using the new positions. The window keeps the visible row heights, folds and scroll anchor. A counted, quiet file can return to the journal even with a watcher. Reading a closed thread through `kit read` uses a private copy and leaves the thread closed.

A cold, quiet ACP conversation needs no agent process. The journal serves its last 200 items with absolute places. A reconnect can include up to 800 more. Earlier pages are range reads. The journal first checks an optional position against the message ID and timestamp. A lookup by ID ignores invalid JSON outside the requested range. Search checks one item at a time and the first write that needs the conversation loads it in full. An unreadable record anywhere in that range stops the read and preserves a private copy. The engine never saves the displayed suffix as the whole conversation.

The first message in a whole ACP copy requests a fork when supported. A boundary inside a conversation or across speakers requires a fresh session with the local history. A new turn in the source invalidates an outstanding fork, including one still waiting for its reply. The bridge records this boundary with the rest of the handshake. It discards a late fork result, falls back to a new session and refuses to send to a reused source ID.

Wire 26 adds notices for a partial answer at the length or step limit. A refusal is still an error. Login uses the installed agent catalogue. The error card shows a future reset in local time with the date for a different day.

## Idle agents and helpers

Only the four most recently idle agents stay ready, for up to twenty minutes. A draft can have one other agent starting ahead after 400 ms with the same agent, folder and settings. More typing keeps the first deadline. A new edit after four minutes can prepare a fresh host. A host nobody used expires after five minutes. A queued message, pending question, live command or unacknowledged write keeps the agent out of the idle pool. The engine tells a surplus host to stop and retains the connection through the last receipt. Saved unwatched transcripts can leave memory as soon as the host ends.

On an M4 Pro with macOS 27.0.1, the release test with a local Codex stand-in took a median 12.31 ms for a ready reply and 27.93 ms after resuming the same session over 11 pairs. The idle host used 2.67 MB and its stand-in used 1.43 MB. Four hosts used 10.77 MB and four stand-ins used 5.74 MB. These figures exclude provider startup, MCP, inference and network time. To repeat, build `cargo build --locked --release -p engine --bins --example stand-in` and run `cargo test --locked --release -p engine --test whole -- cost_of_resuming_codex_after_the_idle_host_retires --ignored --nocapture`.

Closing a thread removes its row and marks it closed in the journal immediately. A fully caught-up idle agent can remain in one of the four slots for 250 ms. Reopening cancels its pending shutdown. A new host event or the deadline ends the wait, drops the bridge and clears the saved run. On startup the engine dismisses hosts still attached to closed records. A confirmed stop checks the turn and bypasses this wait. Only the host waits for termination.

The host follows descendants across process groups in its own session. An agent's shell in another group is still its responsibility. A separate login session, in particular a new engine started by the client, is independent. To find a child born and orphaned between scans, Linux makes only the separate host a child subreaper. macOS checks the children adopted by launchd in the host’s session. The host rechecks ownership, start time and session and signals a verified pidfd or audit token. A new session or an ignored hangup with all three streams redirected to files or closed preserves the branch. A remaining pipe still indicates a connection. An ambiguous extra child can prevent a Linux memory or port reading. Only the explicit chat caller is inherited. A program's directory follows the private bin and the login PATH.

A helper for models, history or limits polls nonblocking pipes under a single deadline per exchange. It can read a partial UTF-8 reply over several calls. The last nonblank diagnostic survives an exit without a newline. No reader waits on a pipe after the helper leaves.

## Continuing in a terminal

Wire 19 adds a terminal request, a terminal ID in a row and a notice for an unreadable history. The window passes an argument vector to the engine executable beside it. Only a built-in profile selects the program. A new session can use the checkout creator. A resumed one uses the chat folder and supplies the original caller to the native kit. The launcher passes explicit settings to Claude Code and Codex. ACP uses each provider’s own interactive arguments.

Before resume the launcher holds an exclusive lock in the private home. The engine checks the chat, session and agent, ends an idle host and waits for its exit. The launcher waits up to five seconds on a question or queued message and up to seven seconds for background work or host exit. Both deadlines start with the first request. A new agent without a lease replaces the launcher via exec so its PID matches the one Core reports. The grant reaches the journal before the reply. A restarted engine still sees the lock. A return from the title bar checks the exact launch ID in the local Core list and again on that terminal before closing it. The launcher waits for the agent, including across keyboard interrupts. An abrupt kill of the launcher alone could release the lock while a detached agent survives.

A paste requested by a panel or a comment carries the lease of the resumed thread or the address of a pane dedicated to a new agent. The window checks the target again against the focused pane and the latest report from Core. A paste needs a live channel, bracketed paste mode and text without terminal controls. It adds no return key. If the pane is missing or cannot accept a draft, the text goes to the clipboard and the comments stay pending. Success means the pane queued the input. The CLI does not acknowledge the draft.

After release the engine reads the record once. Matching uses the sequence of user messages on the current leg. A shorter record needs the last known user message as an anchor. Repeated text in a truncated history can be ambiguous. New turns get fresh local item IDs and keep provider turn IDs. If no boundary can be found, the local record stays and a notice explains the gap.

On return, save the whole batch including any receipts for pending messages. Publish the complete page to each watcher before the sidebar reports that the terminal has released the thread. This keeps both the recovered history and the missing-history notice available at the first editable frame.

## Fonts and background alerts

The integrated window loads the static OFL families from `assets/native-fonts` and keeps the terminal's JetBrains Mono and symbols. The two keys of `kit.font` are shared with installed mods. A null code choice follows the terminal. The UI thread tracks a font revision so changing a family or size invalidates existing row heights and the layout of diffs. The terminal keeps its own settings.

On Apple platforms, the native text system holds up to 256 sized CoreText fonts, keyed by font id, size bits and whether a boundary breaks ligatures. For explicitly unkerned, non-ligating code in the three bundled mono families, it checks that CoreText gives the 95 printable ASCII characters a fixed advance at this size. Up to 64 face and size combinations keep those glyphs. Tabs, multiple fonts, Unicode and other text still go through CoreText. Run `cargo test --locked -p gpui-pre-apple --lib text_system::tests` on macOS to compare the two paths.

The window tracks status alongside each confirmed thread directory. A new question or a working-to-idle transition outside the active chat can play Herdr's blocked or done sound. Child completions stay quiet. So do child questions when the parent is visible. Reconnection clears the baseline.

The native chat and terminal handlers share the existing notification channel. The window inherits the configured delivery until the person changes it. Chat notifications carry the agent name and status to the system. Keep the title inside the app because it can contain prompt text. A response belongs to one chat creation, turn, agent and session. Verify that the action is still current and suppress it for a visible or muted thread. The Dock count deduplicates a session represented in both a terminal and a chat. A quiet conversation remains in the inbox.

## Ports of local commands

A chat with a local host can request a snapshot of TCP listeners belonging to its child commands (wire 39). Keep the action on an idle row until the host actually exits. Never infer ownership from saved steps, external sessions, a terminal, or a previous turn. A new turn, removal or a disconnect invalidates the displayed result. A click on a number copies the number alone.

On macOS and Linux one worker at a time checks the authenticated host socket, generation, ancestry, session and owner. Inspect at most 64 commands and retain at most 64 matches with a 500 ms scan budget. Linux matches file descriptor inodes in the same network namespace. The macOS SDK helper reads socket details from the child's own descriptors. Recheck ownership before delivery, tell only the requesting client and mark incomplete results. There is no polling, connection attempt or automatic replay. Neither addresses nor command lines enter the response.

On Windows the engine receives the agent and job handle numbers over a one-time pipe from a host it started. It borrows query access to that job during identity checks only. The host still owns cleanup. Check job membership and SID and exclude Windows console hosts before querying the local CIM provider. Only wildcard and loopback listeners qualify on every platform. A single worker asks for TCP listening ports and process IDs for up to 64 commands, waits up to three seconds for results and checks each Windows object again before delivery. A stalled provider cannot accumulate workers. A recovered host keeps serving the chat but cannot offer ports until the next fresh host starts.

## Terminal pages

A terminal page keeps the project it started in. The selected pane supplies the working directory for Files and Changes. A local lookup resolves both branch and checkout off the window thread. It updates the page only if the pane still names that directory, and moves the file watcher only for the visible page. Leaving an agent in a split preserves that checkout. Remote paths stay on their machine.

The folder menu and the terminal key open a shell in the middle. Core labels these shells `native=main` and the side shells `native=terminal`. They share the terminal renderer, key handling, link routing, frame counter and one connection for status updates. Only side shells count toward the twelve slots. A page keeps its original project, and the foreground directory determines where the next shell starts. A saved address has to identify a live main shell again to be restored.

The terminal menu asks Core for connected machines on demand. A remote shell starts with the machine's own default shell. The machine is part of every address, including split panes. The app checks it against the saved tree and the live labels. Only the machine can resolve the working directory. A missing directory can fall back to that machine's home once. A timeout is ambiguous and gets no retry. A remote row can name its directory for display, but has no local checkout. File links on that machine skip local path resolution even while hovering. Optional panels receive only `{away:true}`.

The built-in Files and Changes tabs can read a connected terminal's Git worktree through Core. The reader sends fixed Git commands with a separate working directory and arguments. Only a snapshot from the same machine name, ID and uninterrupted connection can supply a file or diff. The reader watches the live Core event stream and invalidates on a missed interval or lost subscription even if the ID and sequence number are unchanged. Core's `since_ms` describes a disconnection and can be absent while connected. A changed connection invalidates the reply and the old selection. A new search or a change of terminal invalidates the previous request in GPUI. The panel accepts up to 2 MiB and 20,000 rows per result. It has no local fallback and offers no edits.

Before restoring a remote page, the app checks machine identity on both sides of the list of live terminals and keeps the event stream open through the request. If the machine is missing or changed, its saved pages stay in the window preferences. The Core subscription and the machine chooser can each trigger another check. They only attach existing, labelled shells. The current page at the time of the reply decides which page is shown.

The foreground window updates `herdr.seen` for the agent turns in visible panes. Zoom hides the other panes. The window keeps the highest outstanding mark until the Core event arrives. A later lower mark from another client survives until a new turn or a fresh visit. The menu checks the session and turn again before lowering a mark. At most one label write per terminal runs at once. While it runs, the latest requested mark takes the next place.

The list uses two borrowed slices for chat rows and terminal metadata. A plain terminal page holds no chat draft and has no undo entry. Closing it returns to the originating chat if that is still in the list. A background shell ending does not navigate. A terminal opened from another terminal has no source chat.

A single sidebar key can hold a split layout of several main shells. The page keeps the key of its original shell even after that shell exits. A leaf has its own Core address. The focused leaf supplies the directory, program and keyboard target. GPUI measures the leaves and Herdr chooses the neighbor in the direction of travel. At startup the window validates saved trees and rejects duplicate addresses, prunes missing shells and collapses single-child containers including the root. Only closing the last pane removes the row.

Wire 25 adds a batched identity lookup per window. It matches a Claude process first, then a named session of the same agent. Unknown positional arguments stay in the window and can be compared by their in-memory hashes. For a fresh Codex it assigns the oldest remaining record by folder and start time after reserving exact matches. A generation rejects stale responses. Seeing a match cannot open or resume a chat. Marking a name on an unopened session stores its header as closed in one transaction. A pin keeps the header visible. The first watch or message loads the record.

The main agent and its associated chat share the chat's position, pin and parent. Core supplies activity. The window hides the duplicate while both exist. Undo can open a locally identified session that was only ever a terminal. To go back to chat the app checks the selected session at the press and rechecks the live foreground process or lease with Core before ending one pane. A side shell beside the agent remains. The engine saves the position of a returning terminal before telling the window about its chat. An already open chat keeps its position. A plain shell, ambiguity or missing bracketed paste leaves a draft on the clipboard.

## Terminal panel

A trial uses the same eight-character random suffix for its home and its private Core session. The session name starts with `native-`. Core includes it twice in a socket path and reserves room for a temporary suffix. The trial test runs `hc exec` in the canonical bundle environment, including the longer macOS path under `/private/tmp`.

The integrated build attaches Herdr’s own terminal view to a local Herdr Core terminal. Core holds the shells across window restarts. Two labels identify a native side terminal and its project. A change of directory in the visible shell affects the next shell opened from the keyboard or the sidebar. The plus button in the side panel opens a shell in the chat folder. The sidebar can also start a shell elsewhere without changing the thread or adding a project. The working directory goes directly to Core, including spaces and shell metacharacters. The terminal shortcut opens another shell (Cmd-T on macOS), the panel shortcut (Cmd-J) opens the group, gives it focus when the composer has the keyboard, or hides it when it has focus. Cmd-W inside the terminal ends the selected shell. The terminal section in keys.json controls search, clipboard shortcuts and text sent to the shell. Escape inside the terminal never stops a chat. Install and login actions use the same shell in the chat folder. Refreshing the agent list asks the engine to check executables again.

One events.subscribe stream from Core updates the foreground program and working folder of every attached terminal, even in a hidden project. Shells show their folder. Programs show their name and a lit icon. The window remembers the selected Core address for the last 50 projects. On restore a missing address falls back to the newest shell in that project. Terminal links reuse Herdr’s path resolver. The chat file viewer handles local paths and line numbers. A remote address never supplies a local file.

All projects share twelve side terminals. A launch reads the live list from Core, oldest first. At capacity, only a hidden local shell with the same root and foreground PID and no child process can give up its slot. Core's keep flag means recovery across restarts and applies to all of these shells. A second check of the address, labels, PID, foreground and process table precedes the close. Core offers no atomic conditional close, so a change between the check and the call is still possible. Without a local Unix process table the panel asks for a manual close at capacity.

Run `scripts/test-native-terminal --desktop` on macOS or Linux for the integrated window. It imports two synthetic project folders and transcripts through the trial executable. The app host runs the GPUI test window with the regular engine, a stand-in and an independent Notes tab. Each theme reopens the same disposable profile in a second process. No Core or provider login is needed. The `--no-opt` option matches the Linux CI build.

Run `scripts/test-native-terminal` with `hc` and `jq` on PATH. It creates a separate home and core session per theme, runs a shell in a disposable project and stops that session afterwards.

## Markdown files and document pages

`feed::Sheet` holds the whole file, including reference definitions and heading positions. `Page` shows the first 60 blocks, then up to 60 more per animation frame until it reaches 300 or the end. A continuation button opens the next 300 in the same steps. A line or heading jump admits enough blocks immediately. A converted Word, slide or notebook page admits 200 blocks at a time. Both use the same virtual list and keep the last paragraph in view when the button is pressed. The diff between two versions uses just the admitted slices and a separate marker for the continuation button.

The list measures a margin of 1.5 viewports. A selection keeps its anchor, all intervening paragraphs and the visible rows even on a single wheel stroke to the end. It adds other admitted paragraphs in groups of 16 on each side per draw. G25 lays out earlier paragraphs above the scroll anchor. Each paragraph passes its starting byte to B38 so logical order survives replay. The Files panel can reuse a measured off-screen paragraph while its bounds, text, marks, language, fonts and other display inputs still match. A cleared selection returns to ordinary clipping.

A selection on a page has byte ranges in one file. Each block records the extra bytes it inserts for links, dollar signs, table markers, code fences and tabs. A drag across cells takes its quote from the first to the last file byte. A highlight goes the other way, clipping the source range to each cell or paragraph. The clipboard keeps the visible text. Only a part of one line stays highlighted after the comment is saved.

## Reply tables and pictures

A linked thumbnail keeps the original file and its destination separately. The primary button follows the link. The secondary button offers the destination and file actions, each addressed independently. A thumbnail with no usable link opens the viewer. Only local files supply pixels.

Files and answers use the same table parser. Each table owns its column widths, alignment and exact source range. A row is a separate list item. When the last cell grows, earlier rows can wrap differently, so the end of the block is part of their layout key. The copy button has space of its own in the last column.

Picture reads use the file name, the step time and the display size. A later write to the same file can supply a new step. If enlarging an older picture would substitute a different timestamp or byte length, show the cached original. The cache may evict files out of sight when it exceeds 96 MiB or 600 entries. On failure a five-second timer requests a redraw. Only visible requests start another read. A read that exceeds eight seconds gets at most three attempts for that step.

## Message rail

Each conversation feed holds a small index of personal messages, keyed by their original IDs. Growing paragraphs and command output do not rebuild it. The last visible prose answer supplies a preview. The engine can stream earlier items from the journal into the same index, with at most 200 characters of each request and 400 of the reply. The ID and timestamp of the first loaded item anchor a late reply. If pages arrived meanwhile the feed keeps the loaded entries. An uncounted prefix goes through the same single reader and position shift as ordinary history.

A wheel event in the panel advances its selection after 14 points of travel in one direction. The list moves only on a press or Enter. A jump beyond the current page requests one section around the chosen ID. Only the old numeric fallback needs to work back from the live tail. A different thread cancels a pending jump. Filter results hold offsets into the index and match only personal messages.

## An assignment with a structured answer

Wire 42 adds a result to the native engine’s private command. For example, an agent can ask for one boolean in the current task.

```sh
kit new --report --schema '{"type":"object","properties":{"verified":{"type":"boolean"}},"required":["verified"],"additionalProperties":false}' 'Check the cart'
```

The child sees the schema and submits an object on stdin to `kit output -` during its turn. It can correct an invalid submission. Repeating the accepted object succeeds without a second delivery. A different object cannot replace it. A final answer consisting solely of the object also works. The engine submits no extra prompt for correction. The parent sees the checked object or an error with a link to the original answer. A follow-up assignment has no schema unless the sender asked for one.

The schema is a bounded subset of JSON Schema. Each object declares properties, optional required keys and an optional boolean additionalProperties. Arrays have items. Scalars accept string, boolean, number, integer or null and an optional enum. A description is allowed. Other keywords and duplicate keys are rejected, including in unused branches. No reference is followed. Limits are 8 KiB for the schema, eight nested levels and 12,000 bytes for the object in its envelope. The schema and accepted value are part of the task’s journal transaction. The usual handoff, grouping, interruption and stop rules still apply.

## Continuing in another thread

The window sends the original chat ID and an optional message ID and timestamp. The engine includes the boundary item, copies public message text and step output, then formats the record in a worker. It never follows paths to logs or copies private thoughts. An ordinary handoff includes current tasks and a fallback live read. A prefix gets neither. The engine writes a private, read-only Markdown record under `handoffs/` in the engine home. Only identical records can share a path. Existing symlinks, extra hard links, wrong modes, foreign owners and changed contents cause refusal. A later save expires obsolete records after 14 days.

The short excerpt budgets 36,000 characters for conversation and 2,000 for tasks. The newest answer and the first and newest requests survive truncation. A longer outer fence encloses pasted Markdown and command output. The destination shows the next instruction above a folded copy of the brief. Its model and effort are independent for each agent. Paid speeds require an explicit choice. Direct continuations create independent threads. A full handoff transfers children, the obligation to report and queued answers only after acceptance. New reports use Kit’s `report` envelope. The previous `reply` form still opens.

## PDF pages

The panel holds a list and a single-page view with the same renderer. The list keeps its scroll handle while the reader turns pages. The renderer draws visible pages and one neighbour on each side in steps of 200 points at double density. A single page asks for at least 1,000 pixels across, subject to the same 24-million-pixel budget and 16,000-pixel limit per side. Copy and save hold the selected bitmap through the file dialog. Only the worker converts it to a PNG. A failed refresh drops the old renderer and its key bindings.

## Storage in Settings

Opening Storage measures logical file sizes in the background. Recalculate asks for a fresh scan. The limits are 4,096 entries or 250 ms, with a visible warning for an incomplete count. History including the SQLite side files, undo data in turns, pasted text and pictures are read-only totals.

Only version directories inside the native preview cache qualify for cleanup. A person may explicitly confirm removal after 24 hours of disuse. The weekly sweep uses the same checks with a seven-day minimum and a 100 ms scan budget. A fresh entry, unfinished conversion, link, unknown name or incomplete inspection protects that version. Check directory handles and verify each stamp on removal. Never recursively remove a version directory. Quick Look results use the fixed name `quick.png`. Unrecognised older output names stay on disk.

In a managed installation, a separate confirmation can discard an unqueued update ZIP. Under the updater lock recheck identity, build, modification time and queue. Leave the installed versions, the rollback copy and automatic download preference alone. Tell the person when auto-download can fetch the same file again.

## Switching between previews

A file address keeps the path, source lines and a query or fragment separate on the way from a chat, a file, the terminal or a page to the native view. The file URL is built from the resolved path. The suffix must leave that path intact and gives no access to another folder.

Each Files panel owns three WebKit slots. The editor keeps a weak reference to its slot. Only the visible view handles links, file requests and saved downloads. A preparing page can also report a dialog, so a form that asks a question before painting cannot deadlock. A newer visit cancels an unfinished lookup and drops its pending view. The preceding document remains visible for up to 350 ms, using the same panel width. On a file change the header offers a reload. It leaves the page, its scroll position and its inputs alone. Closing the last owner detaches the delegates, observers and script handlers, then pauses playback and cancels loading. The operating system may retain the view beyond this point. Page lifetime follows its window independently of an engine handover.

The native view has an independent backing scale and follows the window’s content zoom. For 90 ms after a splitter movement the old layout stays clipped to the new panel. The page keeps its form, keyboard and scroll position. A film only gets the area of its player. The rest of the panel remains available to GPUI.

The input adapter in `web/src/selection.js` runs in an isolated WebKit world. It reports a trusted press to Rust, with independent fields for the selection, link, media, presentation timestamp and any readable inline pixels. The receiver checks the main frame, age of the last input, field lengths and coordinates. Only the visible view can open a menu. Frame export uses a private directory, a bounded FFmpeg job and a single PNG. Explicit local downloads use a directory handle for the checkout or the external page’s folder. A symlink cannot expand that grant. A page may suggest a new base name with the original extension. The completion notice holds the path chosen by the writer.

A preview without a persistent profile belongs to its application’s worker queue. Its private directory goes away with the last window or worker. Profile-backed windows still share versioned previews on disk. A request to play sound reserves the current turn on the window thread, then finds the file and launches the player on a worker. Cancellation invalidates that turn before stopping the process. A worker finishing late stops its own child. When ffplay is used, a reader drains the error stream without retaining its contents. The UI polls for completion without waiting on the reader.

A page can request a text copy from a button only with current user activation. The isolated event handler enforces the limit of one million UTF-16 code units (1,048,576) and only the active view can write. WebKit handles selection and editing through its own AppKit responders and undo manager. A common in-page list gives both backends the same placement and keyboard handling for a single-choice field. Only local document previews run these scripts.

If a browser rejects a film, try one private playback copy. Read from an already opened regular file up to 256 MiB. The converter reads a pipe, with a list of supported demuxers, a 30-second deadline and a 96 MiB output limit. Recheck the file version before display. WebKit gets H.264 and AAC, Chromium gets VP8 and Opus. A second rejection or a missing converter leaves the frame view available. Copy, open and frame export keep using the original.

## File actions

The External editor setting in Settings adds an explicit file action for VS Code, Cursor, Zed or Sublime Text. System is the default. As in [Orca’s preferences](research/orca.md), the selection survives a restart. Only a fixed ID is stored. The app looks for the selected launcher on demand in recognized installation directories outside the project. It checks the resolved path, settings and file again, and passes the path as one argument. A missing editor leaves Open with available. No launch, installation or probe runs when changing the preference. Remote files have no local editor shortcut.

Name searches share one walk per folder. A lock protects the reservation, and each checkout completes independently. An index holds at most 200,000 paths. It expires eight seconds after completion and is discarded after a minute.

`papers::Revision` carries a content version for a complete text and size and modification time for a partial or binary preview, plus the file identity and change time on Unix. The editor, page and preview use the same identity. A reread that overlaps a save retries against the current version. Replacements use a temporary file beside the canonical target and check the link and contents again before the rename. As with other clients of the filesystem, an uncoordinated writer can still race the final check and rename.

The editor queues private drafts after 700 ms without typing. The file view flushes them at window close and app quit. A failed write remains queued unless superseded by newer edits or a deletion.

The desk keeps the target of an action in a value shared by the menu and its buttons. A file has a path, optional source lines and a separate HTML query or fragment. A picture may also have an original address or a link to another page. The draft keeps edited text as a shared rope. A new menu gets its own focus handle so a slow lookup cannot fill a later menu.

Only the desktop registers `menu::links::Desktop`. The app looks up handlers through Launch Services, XDG or Windows. Paths and URLs travel separately from command text. A WSL path is converted on the worker. On Linux the selected browser gets a local page with a query or fragment through GIO's URI API. A path on its own would discard the address after the filename.

A file on the clipboard, its path as text, and its pixels are distinct actions. The system adapters write file URLs or PNG data on macOS, URI lists or PNG on X11 and Wayland, and file drops or bitmaps on Windows. The window tests use their own GPUI clipboard and download directory. The macOS adapter test uses a named private pasteboard.

Saving a copy writes a temporary file beside the requested destination and publishes the finished bytes without replacement. A second save can choose a numbered name. The notice holds the actual name returned by the filesystem.

## Answers across pages

Each watched page keeps separate progress for its own form and the card it displays on behalf of a child. The child's own page has an independent form. Progress belongs to one turn and one instance of the full question. Withdrawals invalidate that instance immediately, including when a replacement reuses the same ID before the next frame. An outstanding answer keeps its submitting page available even after the eighth cached page. If another question is present or the person has already changed a multi-part answer, the window sets the previous words aside with that conversation's parked drafts. The person can recover them separately after the question. A late refusal cannot prefill a replacement question.

A returned answer stays in the field while that card is still open, even after a visit to a different thread. An explanation typed after a denial on the same permission card can continue it. Clearing the answer releases the field. The window keeps a weak reference to the card and saves only the recipient with the draft. Replacing the card, changing the recipient or reopening the window puts the words and their attachments aside for explicit recovery.

## Answering with files

The local desktop card can add files and explicitly paste a picture, following [T3 Code’s separate answer attachments](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/question-attachments.md#L1-L14). Each step keeps its own choices. A refusal lets the person replace an earlier file without discarding other answers. Ordinary composer attachments stay with the draft. There is no clipboard read until a click. Dropping an unsubmitted form frees its temporary pictures.

Wire 45 defaults this capability off. Permission requests, fixed choices, a child shown through its parent, remote sessions and WSL have no attachment controls. A supported form carries up to 100 selections across all steps. The engine checks files off its main loop, then checks the session, exact form, destination, turn and prior answer again. The bridge delivers an escaped list of paths as answer text. A lost receipt leaves a warning to verify the result before resending. The client never replays it.

## Interactive answers

`feed::visual` reads fenced JSON. Its expression parser has local scalar names, a closed set of math functions, short circuiting, size and depth limits, and a budget for repeated output. The order of object members matters in `let`. A malformed block produces a local error. While the fence grows it occupies one placeholder. Pages of source files keep their code.

`feed::view::visual` stores the last 32 active drawings per feed by message, position and exact source. A change to an input or the window language recounts the scene. The chart and its table share one set of samples. A GPUI canvas paints paths and marks, with text and controls in ordinary GPUI elements. The feed requests remeasurement of the affected row on a size change. Choice and repair events append to the current draft. They never dispatch a turn.

`engine::kit::guides` packages the original Herdr chat plugin as application data. At startup it materializes it under the private engine home. A mismatched tree disables guides. The launcher passes it to chat hosts only. Claude uses a plugin directory, Codex an optional extra skill root. ACP gets an index on its first non-command prompt, separately tagged in the host journal. A resumed adapter remembers which session received it. No installed mod, user skills library or HerdrKit daemon is needed.

Only the painted line and area paths are thinned. Within each uninterrupted run the view keeps the endpoints and both extrema of each bucket in their original order, sharing a target of 640 points between visible lines. Many small runs can exceed the target to preserve gaps. Hover, export and scale still use all values.

## Chats over SSH

Open Settings → Chats over SSH, enter a known host alias or `user@host` and choose Connect. Use this only for your own trusted computer. Its noninteractive SSH environment must resolve `herdr-native` to the installed Native launcher and already have its engine running. The destination uses its own profile, files and agent accounts. Set user, port, identity and jump hosts in the existing SSH configuration. Verify the host key independently before the first connection.

The desktop invokes the system [OpenSSH client](https://man.openbsd.org/ssh_config) with a literal destination, an argument separator and the fixed command `herdr-native --engine desk`. It requires a known key and noninteractive authentication. It disables connection sharing, host key updates, agent, X11 and port forwarding, local commands and a pseudo-terminal. The launcher resolves the selected version and supplies its engine directory. Both sides require the same line greeting before exchanging bounded JSON. Closing the panel retires the SSH process. No additional port, HTTP service, device pairing or auto-installation is involved.

The bridge subscribes to one open conversation. The GPUI panel shows plain text, streams changes, searches titles and paths and can read earlier pages. It supports queued text, a stop for this turn, answers, and a new thread with the selected folder, agent, model and default permissions. A chat owned elsewhere stays read only. Attachments, model and access changes, terminal sessions, local links and remote file operations are outside this channel. Remote files and changes in Core have [their own panels](#terminal-pages).

An opaque token changes across watches, turns, agents, sessions, folders, settings and active questions. The engine rechecks the exact session, turn, folder, settings and question with the mutation on wire 52. Switching computers never moves drafts. Text stays in memory in the local window by SSH destination and chat. If an acknowledgement is missing, reconnect and check the conversation before explicitly sending again.

On Linux, build the engine, `herdr-native-launcher`, stand-in example and `cargo test -p client --test peer --no-run` with the same profile. Run `scripts/test-native-peer --bin target/debug --client <test-executable>`. A disposable Docker container has only loopback, a private SSH server, temporary keys, a launcher and the stand-in. It refuses an unknown key, interrupts a pending question, rejects the stale answer and verifies cleanup after the explicit reconnect.

## Phone access

The optional Rust connector in `crates/engine/src/phone` implements the v2 protocol of [Herdr Kit mobile](https://github.com/KirillSachkov/herdr-kit/tree/53586df/mobile) at `53586df`. The PWA and gateway remain separate. The default v2 connector opens no port. A running engine accepts local commands in the same `HERDR_NATIVE_HOME`.

```sh
herdr-native-engine phone configure shop https://shop.example "Shop"
herdr-native-engine phone status
```

The example names a placeholder SSH alias and origin. The default name is Herdr Native. To send the computer name explicitly, put `--use-hostname` before the SSH alias in `setup`, `configure` or `legacy connect`. The window and the network protocol always treat names as literal text. An optional absolute key file follows the computer name. For the restricted SSH command, put `--stdio` immediately after `configure`. The CLI leaves access off after configuration. The phone button at the foot of the sidebar opens setup, pairing and revocation. When there is no server, the form takes the host, origin and display name. “Save and connect” applies them together and asks for one invitation. Only the CLI can replace an existing configuration. A button press supersedes a pending status poll. Replies from older polls cannot restore a cancelled invitation. The local CLI also accepts `on`, `off`, `pair`, `show`, `cancel OFFER_ID`, `approve REQUEST_ID`, `decline REQUEST_ID` and `revoke DEVICE_ID`. Keep the output of `pair` and `show` private. Compare both displays before approving. Trusted devices can send messages and approve agent requests.

One outgoing SSH process multiplexes independent encrypted sessions. RustCrypto handles P-256, HKDF-SHA256 and AES-GCM. The journal stores the identity and approved public keys. A fresh worker has fresh connection state. A disconnect drops pending approvals and a restart discards invitations. Only an authenticated and approved device gets a local engine subscription. The bridge projects chat data and model choices, accepts bounded uploads and routes actions through an engine check of the live thread, agent and settings. The window supplies 18 RGBA values and the appearance on connection and on changes. No layout or theme path is sent. The effective desktop language travels to the projection inside the engine. A synchronous translation scope selects the same step titles, units and permission choices as the window without changing the language of another connection. An error in a limits query is reduced to a category before transmission. The companion chooses its own controls in the phone’s language.

For Kit 0.17 and later the projection adds opaque, per-connection image references to individual messages. A photo request supplies a chat, a message and a key. The connector checks all three before reading and checks the key again at delivery. The thread’s current folder bounds Markdown links. An explicit image attachment can live outside it. Images must be regular files of a recognised type, at most 25 MiB. A read checks identity, size and timestamps. Original chunks are at most 1 MiB. A thumbnail of up to 720 px can replace a large first look. At most three reads per device and two preview decoders for the engine run at once. Leaving the thread discards these references.

Kit 0.21 can read pages of up to 120 items in the current thread. The live cache keeps the last 2,000. Each view has one pending read and a small set of hints for page boundaries. The bridge waits for the matching engine reply before sending a page or authorising its pictures. A change of language retains the older pictures. Leaving the view or cutting the record withdraws them and cancels outstanding reads.

For a v1 phone, `herdr-native-engine phone legacy` runs in the foreground beside a running Native engine. The gateway can read and send messages in this mode. Stopping this command stops legacy access. The regular v2 configuration and device list stay separate.

- `preview <kit-mobile-directory> [--port <port>]` serves the companion on loopback, by default at `http://localhost:8741`. Its fresh key goes to the terminal or a new file named by `KIT_ACCESS_FILE`.
- `connect <ssh-host> <https-origin> [name]` sends a route digest over SSH to the gateway. It prints the path of a persistent private key file. Changing the origin requires a new file.
- `tunnel <kit-mobile-directory> <ssh-host> <https-origin>` forwards the loopback preview to loopback port 8741 on the SSH host. Both SSH modes require an existing host key and noninteractive access.

An ACP model lookup has a separate ticket for each request. A phone waits for both the engine receipt and the matching result. A previous lookup cannot complete a later one which reused the phone's request ID.

The optional interoperability test imports the original companion Web Crypto module through Node. It uses pipes and an isolated socket. With a checkout next to this one, run

```sh
HERDR_PHONE_MODULE="$PWD/../herdr-kit/mobile/secure.js" cargo test -p engine --lib phone_webcrypto_round_trip -- --ignored
```

With a checkout of Kit and its mobile dependencies installed, run the companion tests and the Rust interoperability test with `scripts/test-native-phone`. To include both appearances, give it an unused browser session. For example

```sh
scripts/test-native-phone --companion ../herdr-kit/mobile --browser native-check "shop-$$"
```

This starts the original gateway on two ephemeral loopback ports. Two temporary engines run stand-ins. A canvas video track carries the matrix of a real, temporary invitation through the original scanner. The test compares the six digits on both sides, follows the desktop palette, interrupts an upload and checks the retry. It also checks the offline shell, the separation of computers, limits and draft state. It closes its own browser and processes. A device camera, the operating system’s installation prompt and TLS on a personal server still require a separate check.

To test desktop installation, use a local Linux image containing Chromium with CDP PWA support, Python 3, Xvfb, xauth, dbus-run-session, xdg-utils and fonts. Run `scripts/test-native-phone-app --image <local-image> --bin <directory-with-linux-engine> --companion ../herdr-kit/mobile`. It copies the public assets and the engine to a read-only mount. A networkless, unprivileged container with an empty private home installs the companion, chooses its own window, checks icons, stops the preview, relaunches the installed application twice and removes it. No browser profile or debugging port is shared with the host.

For the companion’s simulator check, run `scripts/test-native-phone-ios --self-test` to validate the observer. Only a disposable GitHub-hosted macOS runner can run the simulator part. In the [native workflow](../../.github/workflows/native.yml) the runner builds the engine, installs the pinned companion dependencies and runs `scripts/test-native-phone-ios --companion companion-source/mobile` with `HERDR_PHONE_ENGINE` set to the engine it built. The runner creates a private simulator, builds the UI test before boot, then runs the compiled test on that device. XCTest [opens the local URL in Safari](https://developer.apple.com/documentation/xcuiautomation/xcuiapplication/open%28_%3A%29). The runner stops a timed-out test process group before removing the simulator. If device creation times out it can remove only one new match for the random name, device type and runtime.

A site installed on the home screen may start [below the status bar](https://developer.apple.com/library/archive/documentation/AppleApplications/Reference/SafariHTMLRef/Articles/MetaTags.html). The portrait probe reports screen and viewport dimensions separately. Before tapping, XCTest requires the foreground web view to occupy the exact reported area. It checks system appearance separately in Safari and the installed site. The clock starts before the system command. Only a trusted tap on a visible control counts. At landscape width it opens the gallery with a temporary thumbnail and checks the controls against the system insets. Only a newly loaded document under worker control can confirm offline access. Physical camera, touch and device tests remain separate.

For an interactive check, start a disposable stand-in preview and the companion hub on loopback. Keep the preview engine running. Set `HERDR_PHONE_DEMO` to the directory containing the demo bundle, `HERDR_PHONE_SITE` to the local HTTP port and `HERDR_PHONE_UPLINK` to the local hub port. Run `cargo test -p engine --lib phone_in_a_disposable_preview -- --ignored`. Read the temporary invitation and pending request from `phone-check/status` in that directory. Keep both private. After comparing the digits in the browser, atomically rename a file containing `approve <id>` or `decline <id>` to `phone-check/request`. Use `revoke <device-id>` to check disconnect and `exit` to finish. The fixture refuses to reuse a check directory and times out after ten minutes.

## Installation and updates

See [the procedure](updates.md). The launcher owns a private `.local/share/herdr-native` under the selected home. It stores a build by the SHA-256 of its archive, a relative `current` link, update records and a separate `data` directory for the profile, engine journal and panel state. It derives a short Core session name from the installation path. The window enables checks only for its own installed binary and matching engine home. It waits twelve seconds, then wakes every fifteen minutes. The selected interval gates network requests. Checks and changes run outside the UI thread.

The channel, release tag or exact branch commit, platform and digest identify the package. The launcher checks its own digest and provenance in the bootstrap script. Rust checks the ZIP before reading entries. A selected file is held in a private copy. Only a fixed set of plain files can be extracted. The three programs must pass a probe of their common wire version in a temporary profile. The launcher holds the update lock through installation. It takes the shorter switch lock for the final engine check and exchange. The engine tells the updater which agents are busy without starting probes or watching a thread. Once the engine agrees to leave it accepts no further sends. A compatible engine reattaches to the existing agent hosts. Only this handover marks them for retirement. After the last queued reply, an old host waits two seconds for late events or child reports before freeing its session. A routine reconnect keeps the usual idle timeout.

A staged state file and switch record precede the change of link. The new engine must answer before the state is committed. A failed start restores the previous link and engine. On the next start the launcher recovers an interrupted exchange from the committed state. The journal lives outside the versions, so rolling back keeps the latest conversations and keys. Three previous programs and thirty dated actions are retained. The test command `scripts/test-native-updates` uses temporary bundles and local stand-ins for the agent, release metadata and attestation service. Packaging creates no release.

## Crates

| Crate | Holds | May depend on |
| --- | --- | --- |
| `talk` | The conversation: items, events, assembler, messages between processes. Pure | nothing of ours |
| `phrases` | The language, action titles and permission choices for both views | `talk` |
| `agents` | The bridges and the table of ACP agents. Pure | `talk` |
| `engine` | Hosts, journal, chats, files, git, sessions, `kit`; the binary | `talk`, `agents`, `client`, `phrases` |
| `client` | The way to the engine: starts it, comes back to it, asks nothing twice | `talk` |
| `feed` | Rows of a conversation, the list, colours, icons, the words of the interface | `talk`, `phrases`, GPUI |
| `papers` | Files as the window shows them: folders, texts, the rules of saving, documents, tables and PDF. No window in it | nothing of ours |
| `web` | Local pages in WebKit on macOS or a private Chromium process on Linux and Windows | nothing of ours |
| `refresh` | The installed launcher, channels, provenance, update and rollback | `talk`, `client` |
| `desk` | The window and the small program `herdr-native` | `talk`, `client`, `refresh`, `feed`, `papers`, `web`, GPUI |

`talk` and `agents` have no clock, disk, network or tasks: their tests are tables of lines and results, and both have one that saves and reads back before every line of a turn. `crates/engine/examples/stand-in.rs` speaks as Claude Code or as Codex, by the name it is started with; `crates/engine/tests/whole` runs the engine, the hosts and the stand-ins as the programs they are and ends them at bad moments. `scripts/check-native` runs all of it.

On Windows the client connects through `uds_windows` with the same first line and wire version. Profile files use the process user's SID. Reject reparse points along the path and extra hard links on keys and locks. The updater keeps a private file called `current` with the 64 hex digits of a verified package. Switching it by rename leaves running images in their version directories. The two fixed PowerShell commands select the launcher and the panel connector by that digest. The user runs removal from the command outside the version directory. Its temporary copy can then remove the installed program.

### Windows and WSL processes

A host starts each Windows agent suspended, assigns it to a job that kills its members when the last handle closes, then resumes it. Stopping a host retires the whole tree. Replacing the engine reconnects to the host. A short catalogue request owns a separate job and an I/O deadline. Terminal capacity checks use the Windows process snapshot only for native shells.

WSL is an explicit choice on a stopped, empty profile. The window, Core and journal stay on Windows. The selected distribution has a separate Core session. The client runs a fixed script through `wsl.exe`, supplies arguments separately and probes programs with a deadline. Windows sometimes refuses a command of `wsl.exe` for part of a second, with an exit code of its own, -1. A look that changes nothing repeats once after 1 s, then the error carries the words of `wsl.exe`. An agent, a terminal and an installer start once. An application-owned `kit` command forwards calls to the Windows engine. The client maps drives and shares from that distribution at file and project boundaries, including imported history and terminal hand-back. It leaves prose intact and rejects ambiguous or foreign paths.

`scripts/test-native-wsl` imports a single temporary Alpine guest only on a fresh hosted x64 Windows runner with no distributions. It checks the registry path before using or removing that guest. For Explorer, `scripts/windows/wsl-explorer.ps1` checks the exact file identity on the host first, calls `wslpath -w` and `explorer.exe /select,` in the guest and inspects the selection through the Shell. The option and the path are two arguments: WSL would quote them as one when the path has a space, and Explorer then opens Documents. The Linux window checks the file inside its own guest before dispatching Explorer. A selection may return 0 or 1. Other exit codes fail, and opening a file or choosing a program still requires success. The hosted check passes the actual arguments and exit code to the same Rust logic and separately verifies the selected file through the Shell. A host without a usable guest share records the failure separately and checks the private Windows drive. The test needs an empty Explorer session and can close only the exact test folder.

## Merging upstream

Until stage 6 upstream is merged whole, at the end of a stage: our code is in its own crates and folder, and Herdr's files carry only small marked hooks (`// herdr-native:`). After the old window is gone, only the parts that stay are taken: terminals, the core's client, keys, platforms, `vendor/`. A fix we make in such a part is kept as a commit of its own, ready to be offered if the owner wants that.

## Budgets

A figure over its budget turns the check red and stops the feature.

| Figure | Now, 26.12.2026 | Budget | Checked by |
| --- | --- | --- | --- |
| Window, engine and hosts, five threads, one of 4,000 items open | 178–197 MB | 205 MB | `bench/native.ts` |
| The same with three agents writing 125 words a second each | 193–201 MB | 215 MB | the same |
| Work at rest | 8 million instructions a second | 20 | the same |
| Work with the three agents | 341 million instructions a second | 600 | the same |
| Start, until the system shows the window | 160 ms | 400 ms | the same |
| A host, also after an answer of 20,000 words | 2.5–2.6 MB | 3 MB | `check-native --cost` |
| Minified source line, 99th | 59.04 µs at 1,999 UTF-16 units | 20 ms, plain from 2,000, median at 1,999 under six times the median at 500 plus 1 µs | `cargo run --release -p feed --example cost -- --code --check` |
| A frame of the feed, 99th | 3.4 ms | 4 ms, six screens a frame 8 ms | the same |
| A frame of the whole window, 99th: an answer, three agents, typing, scrolling | 1.2–1.8 ms | 8 ms | the same |
| The same with the changes beside it: a diff or its list scrolling, an answer growing | 1.8–1.9 ms | 8 ms | the same |
| Changes in 1,000 files come; a diff of 3,000 lines; 50 diffs in a row, 30,000 lines | 3.4; 5.6; 13.9 ms | 16 ms | the same |
| The same with files beside it: a folder of 3,000, a source of 20,000 lines scrolled and typed in, a page of 6,000 blocks | 1.1; 1.6; 1.6; 3.6 ms | 8 ms | the same |
| Open a source, a Markdown page or a table with 60 columns, excluding background parsing | 7.39, 8.28, 8.61 ms | 16 ms | the same |
| 1,000 sessions in 20 expanded projects, p99, full snapshot and active frames | 1.94 ms full, 1.84 ms scrolling | 16 ms full, 8 ms streaming, changing one title, context, progress or scrolling | `frames -- --thousand --check` |
| 12 readers and a stalled one during continuous answers and tool calls | Kit load scenario | under 150 ms worst for worktrees and a receipt, under 60% of a core for the engine and hosts, under 200 MB afterwards | `weight::streams` |
| From the press on a thread to its first frame | 14 ms | 100 ms | the same |

The headless GPUI dispatcher runs background jobs on the test thread. The frames example times Markdown and table preparation inside the measured frame and subtracts that interval only. On an M4 Pro, `cargo run --release -p desk --example frames -- --check` measured 91.16 ms and 19.63 ms of preparation. An earlier separate parse gave impossible results (−2.46 ms for a page and 28.27 ms for a table). Those values cannot establish a change in rendering speed.

On the same M4 Pro, `scripts/check-native --cost` (release) recorded a 43.52 ms table opening in a run with 830 preview cache entries. Opening a sheet used to create a cache directory and inspect every entry for expiry. Sheets produce no extracted files and now skip this step entirely. The next run measured 8.61 ms. These are individual runs, with the 16 ms limit unchanged.

`bun bench/native.ts --front --check` opens the window before the others for about a minute: macOS draws nothing of a covered one, and its figures are then false. MacBook Pro M4 Pro, window 1180×780.

**Of the memory, 101 MB belong to the system.** macOS on this chip gives them to every program that has drawn a single frame with Metal: a program of 40 lines that clears one picture has the same 112 MB. Another 43 MB are the three pictures of the window at its size. What we answer for is the rest, about 50 MB, so the budget of 150 MB set before the first measure could not be met by any program that draws.

**Work is held in instructions, not in a share of the processor.** On a quiet Mac the cores run slowly, and the same work reads as 25 % with the three agents, on a busy one as a few. The share is printed beside it.

What it took to get there, and what a new view keeps to:

- What turns or blinks is moved by the renderer at 20 frames a second (`feed::icons::spinner`). At the rate of the screen it cost more than the words.
- News of a thread that is not on the screen draws nothing.
- Text that grows is parsed in the frame that shows it (patch B32 of `vendor/PATCHES.md`), not in a second one.

### System clipboard checks

`tests/native_clipboard.rs` checks the GPUI reader with a pair of existing files with spaces and Unicode in their names and a bitmap of known size and colour. Normal test runs exit before opening any clipboard. The Mac and Windows runs require a disposable hosted CI runner. For X11 pass the built native clipboard test as `--clipboard` to `scripts/test-native-phone-theme`. It runs under Xvfb in the isolated container. Add `--wayland` to repeat with a focused GPUI window under a private Weston compositor and wl-copy.

## Diagnostics

Choose **Toggle performance logging** in the command palette or start the window with `HERDR_NATIVE_PERF=1`. Every five seconds stderr receives a `native-perf` JSON record. Each component has a count, average, maximum and count over 8 ms. A stall is the excess delay of a 16 ms timer on the UI thread. A window sample ends after GPUI builds the frame. It does not measure presentation by the GPU. The meter records no titles, paths or prompts. Turning it off writes the final interval and drops its timer.

- `agent-heavy -- scripts/measure-native` creates a private fixture, opens the engine, collects counts and timings and stops it. Pass project directories to time Git status, the tree and file and text searches there. On Linux and Mac, `--running /path/to/shop` with an explicit existing `HERDR_NATIVE_HOME` also uses that running Native engine for session discovery and limits. It can contact the configured providers. The ordinary Herdr profile is never needed.
- `cargo build --locked --release -p desk -p engine --bins --examples` builds the Linux window, engine, simulated agents and seed program. `target/release/examples/seed /tmp/shop-new` requires a new destination. It writes 1,000 conversations in 20 folders, including a 4,000-item conversation, plus a Git checkout and a private home.
- `agent-heavy -- scripts/test-native-window --name shop --speed` uses that Linux build in a disposable offline container, at 1440 × 900 on a virtual display. Use another unique name and `--compare shop` to compare both sets in `target/bench`. The script's help describes mouse and keyboard steps. The detector in `bench/window/film.py` checks lossless 60 fps clips for a blink, a flash or a jump and return. `--prove` inserts known defects into the analysis to check that each is detected. `scripts/test-native-window --self-test` runs without Docker.

The first run used `HERDR_WINDOW_IMAGE=herdr-kit-jobs:latest agent-heavy -- scripts/test-native-window --bin target/linux --name shop --speed` on an Apple M4 Pro, Linux arm64 under OrbStack, Mesa software rendering in Xvfb, three CPUs and 3 GiB. The Linux development profile had debug info and incremental builds off and dependencies at optimization level 0. Each workload lasted about five seconds. The table gives light and dark results for that run. Use the same build and renderer for comparisons. The release budgets above still apply separately.

| Workload | Light | Dark |
| --- | ---: | ---: |
| First visible scroll change in a sequence of 12 wheel ticks, ms | 36 | 32 |
| First visible change after switching thread, ms | 28 | 40 |
| Idle PSS, MiB | 283.23 | 282.27 |
| Streaming PSS, MiB | 287.66 | 286.75 |
| PSS after opening a diff, MiB | 303.38 | 301.80 |
| Streaming window frames | 192 | 179 |
| Mean frame build, ms | 14.51 | 16.44 |
| Window CPU, streaming | 83.2% | 88.5% |
| Engine CPU, streaming | 8.8% | 11.4% |
| Largest stall, ms | 69.09 (Markdown) | 97.52 (source) |

PSS covers the window and engine without stand-ins. Allocated state grew from 2,351,104 to 2,564,096 bytes in each theme. Four clips passed with at most 23 ms between capture samples. A separate Linux arm64 run of the measurement client found all 1,000 rows, 60 search matches in 1.968 ms, replies from both simulated accounts in 33.621 ms and engine RSS of 33,324 KiB.

### Accessible controls

`HERDR_NATIVE_AX_TEST=1 cargo test --locked -p desk --test system_access` checks the message field, a two-line draft, the Settings button and its search field in a separate process per theme, or only in the themes `HERDR_NATIVE_AX_THEMES` names. The Mac test calls NSAccessibility on its own hidden window. A hosted Windows runner uses UI Automation on the test process's HWND. In a non-interactive service session G27 connects a GPUI test renderer to the Windows AccessKit adapter. The log identifies that path. These checks leave system accessibility settings alone. VoiceOver and NVDA still need listening tests.

The GPUI platform adapter turns on AccessKit on demand. A view's paint cache cannot recreate the current tree. G19 rebuilds a cached subtree while an assistive client is attached. G18 lets the test platform connect an adapter and request an action by node ID. The tests read the labels and selected, expanded or checked states from the tree after a fresh and a repeated draw.

An icon button takes its accessible name from the text of its tip. Its shortcut is a separate property. A thread speaks its title, project and state. Its mark also carries the localized state. On controls that open a menu or choose a thread on mouse down, `menu::Press` routes an assistive click directly to that action. A comment in the diff uses the same range as a mouse selection starting and ending at that line.

The message and search editors expose their own roles, translated labels and placeholders. On X11 the adapter publishes bounds on activation, move and resize. The initial origin comes from server geometry. The Linux probe in `scripts/test-native-phone-theme --accessibility` checks seven controls with AT-SPI over a private bus, clicks at reported screen positions and types into the window. It also reconnects after movement and checks a synthetic portal's reduced-motion preference. Ubuntu's libatspi reported cache signal signature warnings with accesskit_unix 0.22.1. Text, actions, geometry and reconnect still passed.

Add `--reader` to include the AT-SPI test and exercise the Linux desktop with GNOME Orca. It reads a different draft in each appearance. A mouse click enters the settings search field. After filtering the list, Tab selects the default editor and Escape restores the draft. The test checks the actual SSML utterances at Speech Dispatcher in order. A dummy output module, a private D-Bus session and a null ALSA device keep the screen reader and sound inside the test container.

## Notices

The model keeps at most six notices. Each has its own five-second timer. An in-app chat notice disappears earlier when its turn is read, superseded or muted. The check uses its target, so an unrelated terminal or update card with the same title stays clickable. The window records their rectangles before painting so an outside click handler can leave a dialog open under a notice. A known engine outage blocks new state-changing shortcuts. The client keeps responsibility for requests it already sent.

The terminal bridge compares successive reports for the same agent and lease. It ignores startup, panes visible in the active window and panes being returned to chat. A response to an in-app or system notification carries a pane address and the identity of the GPUI view. The window checks both before following it to the correct split. System tags are opaque. The bridge keeps the last 256 outstanding responses and discards closed panes.

## Holding and combining messages

Only an explicit choice combines two or more ordinary waiting prompts. The engine checks the exact queue, thread, turn, destination and settings. It validates the replacement before removing any part. Reports, questions, agent changes and a message already on its way prevent a merge. See [Orca’s queue](https://github.com/stablyai/orca/blob/e7cfc802078d93036a51f4c7a35922b5e760a93f/docs/site/content/docs/agents/native-chat.mdx#L105-L106).

Opt in to five seconds to undo under Settings, or choose the clock and a future local minute. Answers and commands stay immediate. One local chat can keep one draft in the same journal as its queue, even before its first turn. Taking it back uses the existing edit receipt. At the deadline the engine checks the directory and attachment paths off its event loop and rechecks the conversation, profile and permissions before moving it into the queue. An unanswered question, a stop or a closed chat pauses delivery. A deadline missed across a restart, or by more than a minute during sleep, needs confirmation. There is no system wake-up. See [bb scheduled send](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/plugins/scheduled-send/PLUGIN_OVERVIEW.md#L1-L21) and [Ghostex undo](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md#L73).

A worker records file identity, length and metadata times from open handles at scheduling. Two workers share a queue of up to 32 checks. Each has three seconds to verify delivery. Even a text-only draft needs the original folder to exist and the saved and active profiles to match. For an inline image the last worker reads and resizes from the verified handle, then checks every path again. A delayed prompt can hold up to 32 MiB of base64 image data. If the workers are busy or the checks time out, the message waits for review. Replacements, changed contents, links, unsupported filesystems and older drafts with no recorded identity leave the message in the tray. On Windows this uses the volume and [file ID](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info) and [basic information](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_basic_info). On Unix it uses device and inode with nanosecond mtime and ctime. The agent still receives paths and can open them later. The checks cannot prevent edits after handoff.

Wire 51 also supports waiting for another turn. The picker offers an acknowledged current turn on this engine, names both chats, shows the destination agent and settings, and previews the draft. The link claims the source once for a distinct new or idle local conversation. The source supplies only a completion signal. The target's own text, settings and file checks stay independent.

An engine receipt exists only after a prompt is accepted with a known session. Each bridge checks the result against its active request. A question holds the link, and only explicit success can release it. Stop, close, failure or a restart before that confirmation interrupts the draft. Once confirmation is durable, the existing one-minute grace period covers the file check. An item already transferred to the queue keeps its message ID across restart. Taking a draft back or sending it immediately cancels its link. A triggered turn cannot start a chain.

A second window can retry a request even after the first window removed the draft. Timed sends keep a 16-byte digest of the accepted message ID in the chat journal through the original deadline, even after an early send. For a live source turn the receipt keeps a digest of each accepted destination and message ID in memory until that turn ends. Restart invalidates the source token. Each list has room for 128 live entries. When full, it refuses another request without evicting an active entry. Ordinary queue edits cannot expel these receipts. An older version may have discarded an edit receipt before this journal field existed.

From wire 53 the queue owns the only copy of the message after release. Its saved appointment keeps the original destination, profile, file stamps and message ID until a host receipt. Each write rechecks this authority after setup and replay. Attachment checks run off the engine loop. While waiting for the host, an unchanged host sequence causes no further reads. Changing a model or access, selecting another agent, or substituting a file withdraws the prompt for review. Editing or removing it relinquishes the appointment. A known receipt retires the guard without a second send.

In older journals a confirmed trigger may leave a message ID without its destination. Recover any host receipt first, otherwise hold the item for manual review. An old timer already reduced to an ordinary queue entry without an ID linking it to a timer is indistinguishable from an ordinary prompt. Paths can still change after the agent receives them.

## Goals and suggested prompts

The [Codex goal processor](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/app-server/src/request_processors/thread_goal_processor.rs#L89-L165) can start another turn as soon as a goal becomes active. Only explicit controls in a connected, caught-up conversation send a request. The command carries the thread, folder, agent, settings, last turn and last visible objective. Starting and resuming require the settings used for the last ordinary turn. The engine does not replay a pending change after disconnection. Read the goal to resolve an unknown outcome. A provider notification supersedes an older read in flight. See [Orca’s goal operations](https://github.com/stablyai/orca/blob/8e1787743aa9d01b6bf02b7eb24d68965bb28d87/src/main/codex/structured/threads/codex-structured-thread-goal.ts#L25-L53).

For [OpenCode](https://github.com/anomalyco/opencode/blob/a8fe768419b218adf18861efc1f11dd5c4de6dad/packages/cli/src/acp/sessions.ts#L115-L129) and [Grok as observed by Orca](https://github.com/stablyai/orca/blob/8e1787743aa9d01b6bf02b7eb24d68965bb28d87/src/main/acp/acp-dialects/grok-goal-updates.ts#L9-L35), a matching ACP session can report its own progress. Unsupported statuses leave it unchanged. No goal follows a fork or a change of agent.

A [Claude suggestion](https://github.com/stablyai/orca/blob/8e1787743aa9d01b6bf02b7eb24d68965bb28d87/src/main/claude/structured/turns/claude-open-turn.ts#L393-L408) belongs to one successful result and carries its event ID and session. The app does not request generation. A question, new draft, queued message or new turn prevents overwriting the composer.

## Title suggestions

Rename offers a separate Codex request when a known model is installed. It takes up to 600 characters from the visible user message or title, and up to 100 for style. Review the complete prompt and model before committing tokens. No file or transcript is attached. The result can fill the name only after a second click. An explicit rename, a new turn or a different conversation invalidates the proposal, even if a later edit restores the earlier title. This uses a persisted name revision and a conditional write.

Wire 47 separates suggestion from renaming. A single ephemeral helper competes for the same work limit as the other chats and yields to waiting turns. It starts in a temporary directory, checks the effective restrictions before submitting, disables tools, hooks, project instructions, plugins, MCP servers and tool network access, and leaves no thread to resume. A missing restriction, unfamiliar response, failed connection or time limit drops the suggestion without retry. Remote, WSL, terminal and read-only conversations have no action. The decision to submit a prompt is separate from authentication and installation.

References checked 28.12.2026 include [T3 Code’s thread sidebar](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/thread-sidebar.md#L46), [bb’s title limits](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/apps/server/src/services/threads/title-generation.ts#L198-L205) and [Codex structured requests](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/tui/src/temporary_structured_request.rs#L48-L175). The prompt and code here are original.

## Usage by model

Wire 48 gives Limits both weekly totals and model series from the same cached read. Codex reports per-response usage in newer [rollouts](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/protocol/src/protocol.rs#L2662-L2705). The fallback takes differences of cumulative snapshots per file and the latest turn context. An explicit response ID can disambiguate a copied reply. Legacy cumulative records alone cannot identify copies. Claude message blocks and copied reports share one charge per message ID. Compare [Codex](https://github.com/pingdotgg/t3code/blob/6f2346593c2e55422324678bc92006be16a9466f/apps/server/src/provider/Drivers/codexUsage.ts#L248-L345) and [Claude](https://github.com/pingdotgg/t3code/blob/6f2346593c2e55422324678bc92006be16a9466f/apps/server/src/provider/Drivers/claudeUsage.ts#L61-L96) in T3 Code, read 28.12.2026.

The window receives daily counts and recorded USD amounts without prompts, paths or response IDs. A bounded list retains unknown and excess models under Other. Rates in private settings apply to the displayed week for input, output, cache read and cache creation. Enter a price per million in the chosen three-letter currency. Zero is explicit and blank leaves the category unpriced. Estimates cover only tokens without a recorded amount. They stay separate from charges. No price lookup, currency conversion, historical price model or subscription billing inference takes place.

## One thread with several repositories

The project picker can prepare two to eight local main checkouts. Choose distinct, non-nested roots with different final names. The confirmation shows paths, commits and the fresh branch name. Each repository gets its own branch and linked checkout below one private workspace. Local drafts, changes and index entries in the original stay there. Closing the conversation leaves its worktrees and branches on disk. A partial failure lists the paths, branch names and registrations that may remain.

The agent works from the common parent. Search spans both copies of a file with the same name. Files and Changes switch to the chosen member. The parent has no synthetic combined commit, diff or review by turn. The profile keeps a private sibling index. Changes to checkout identities or Git registrations in either direction invalidate membership. Ordinary commits on a member stay visible.

The worker checks the source again at confirmation. It refuses linked or sparse sources, tracked symbolic links, submodules, configuration includes and filters. Git runs without project hooks, lazy fetch, network protocols or automatic maintenance. Each call has a 60-second limit and an 8 MiB stdout budget. References checked on 28.12.2026 include [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/multi-repo-projects.md#L1-L40) and [Orca](https://github.com/stablyai/orca/blob/e7cfc802078d93036a51f4c7a35922b5e760a93f/docs/site/content/docs/model/multi-repo-projects.mdx#L6-L29).

## Private forms

An active local agent can run `kit secret request SHOP_KEY SITE_KEY --purpose "Test the cart"`. Use one to eight distinct environment names. The purpose is a single line of at most 240 characters. The engine tells only desktop windows already looking at that turn. It waits up to 90 seconds and withdraws the request when the caller, active turn or last reader goes away. A new connection cannot replay it. Wire 49 carries names, purpose, a request ID and receipts. The values and file name stay inside the window.

Click the shield to open the form. Choose a new local file ending in `.env` or named `.env.local` outside the chat folder and Git repositories. The fields hide their values from copy, cut and the accessibility value. Each accepts one nonblank line of up to 16 KiB, without single quotes or a final backslash. A withdrawal releases focus so the rest of a word cannot enter the draft.

Confirm once to reserve the request against other windows. Only a current grant permits writing the confirmed bytes. The window checks the parent directory again and creates a new private file. Existing files are left in place. Each line is a name followed by a single-quoted literal. This is a plaintext file. Anyone able to read it, including a program running as the same user, can see the contents. A successful CLI reply confirms the names alone. Keep the file private and check the names before loading it.

## Agent updates

Choose **Update via terminal** in an installed agent’s model menu. The local Core launches `herdr-native-engine agent-update` with a profile path, ID and language. The helper requires a terminal and a standard launch profile. A trial rejects updates. Check the program, its resolved path, manager and complete command. Enter cancels. An affirmative reply starts another identity check and runs the installer with a restricted environment in a private temporary directory.

Recognised layouts include the standalone Claude and Codex binaries, specific Homebrew casks, npm globals with a matching package entry, and WinGet Claude with a verified App Installer. Unknown ownership, a profile override or an identity change stops the update. WSL needs a verified installation in the selected distribution. Only standalone Codex with an advertised `update` command can receive that argument. Older versions could treat it as a prompt. The terminal warns that restarting the Codex service can interrupt work.

See [Codex install context](https://github.com/openai/codex/blob/8eb11e410dab255ba2cb9ab4545b73e4805a3e1a/codex-rs/install-context/src/lib.rs#L317-L347) and the [Claude Code update instructions](https://code.claude.com/docs/en/setup#update-manually).

## Protocol samples

For one diagnostic engine run in a separate profile, set `HERDR_NATIVE_LOG=codex` (or another agent ID), or `HERDR_NATIVE_LOG=1` for all agents. Leave it unset for normal use. The recorder accepts known protocol tags, substitutes sample text and maps IDs to local numbers before enqueueing. An unknown packet, a full queue or a truncated recording makes the result partial. There are at most 16 slots with 128 frames each and a 1 MiB file limit per slot. The worker saves only filtered packets and their offline event types. Old raw files under `log/` are left untouched.

- `herdr-native-engine protocol list` shows the slots of this profile.
- `herdr-native-engine protocol export 1` validates the projection again and prints JSON to standard output. Review it before sharing.
- `herdr-native-engine protocol replay 1` (or `replay -` for standard input) feeds the same packets through a new bridge and checks the event types. The first changed row is reported. It never starts the agent or executes the captured commands.

These samples can catch a change to the protocol. They cannot reproduce a problem that depends on the original words, timing or the missing part of a recording.

## Go back with files

In an idle local Git conversation, right-click a delivered prompt to return to its beginning or a finished answer to keep that whole turn. Check the directory, number of turns, affected paths and any conflicts. Confirmation makes a new conversation with the earlier history. Both conversations share the checkout. The original remains available and neither agent receives a prompt. A native cut point is preferred. Without one, the new session can be given the retained messages on its first send.

Wire 50 uses the message ID and timestamp. The engine finds the first excluded prompt and requires one complete, exclusive capture per later turn, in order, for the same branch and checkout. It combines consecutive edits to the same file only when the earlier after-image equals the next before-image. Changes to other files between turns stay put. **Edits by another program during a captured turn are indistinguishable from the agent's work.** Inspect the preview. An overlapping capture, an open draft touching a path, conflicting bytes on disk or a missing image prevents approval.

Each client has one preview, valid for 60 seconds at most. A new turn in the checkout, a replacement preview, a disconnect or an attempted confirmation invalidates it. The engine verifies the conversation and the capture IDs again, reserves the copy ID, temporarily holds new work in the checkout and reuses the [per-file restore checks](#changes-by-turn). The combined entry in the original conversation's Changes panel lets the user undo the entire file operation in one action. It also provides recovery if the engine stops before saving the copy. A range with no net file changes only creates a conversation.
