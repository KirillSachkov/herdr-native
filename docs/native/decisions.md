# Decisions

What the owner chose and why. A cancelled decision stays, with what replaced it beside it.

## By the owner

- **HTML and web links** (27.12.2026, [Kit decision](https://github.com/KirillSachkov/herdr-kit/blob/d874e6890b9741366a1e4976d6c5a721bc8be1c9/docs/decisions.md)). A primary click on a local page opens it beside the thread. A right click offers the browser wherever a file is shown, so a page built for a browser can be inspected there.

- **Familiar labels and safe history** (27.12.2026). Keep the wording and visual details of the current Kit setup, including the English place picker. Spell the new option “New work tree”. The owner wants to browse his existing conversations in the trial without affecting work in progress. Only import a separate local reading copy. Do not resume or move a live session.

- **Native core and optional tools** (26.12.2026). Build the engine, sessions, configurable sidebar and the rest of the kit into the fork. Keep the existing Herdr mod interface for separately installed tools such as tasks, the skill library and knowledge. They have their own release cycles and the core must work without them. This replaces the earlier assumption about dropping other panels.
- **The existing setup is part of parity** (26.12.2026). Preserve themes, layout, shortcuts, fine controls and the full agent list. Verify them before showing the working fork in its own profile. The goal is to switch without losing daily workflows and keep developing the fork.

- **A fork of Herdr as a separate experiment** (25.12.2026). An agent had advised staying a mod, because of the cost of merging upstream and of shipping our own builds; the owner chose the fork to get an app that is wholly native.
- **The whole engine is rewritten, everything native, in Rust** (25.12.2026): very smooth, fast, light on memory.
- **Research comes first** (25.12.2026): Orca, T3 Code, bb and the best of today's environments; the best of each is taken.
- **It works well with all agents** (25.12.2026).
- **Everything herdr-kit does is carried over natively** (25.12.2026): full parity is the floor, not one source of ideas among others, and it comes before new capabilities. Only the owner drops one.
- **Everything is checked by tests, development is of the highest quality** (25.12.2026). What that means for a piece of work is in [brief.md](brief.md#quality).
- **Speed is not compared with other apps** (25.12.2026): the owner called it superfluous. Orca, T3 Code and bb are studied for what they do. Our own thresholds for speed and memory stay, so that a change that makes this app slower turns a check red.

## Chosen by agents

- **Continuous reading** (27.12.2026). Use one GPUI list of individual rows for desktop turns and expanded steps. The initial 400 px margin now scales with the viewport (see “Preparation outside the viewport”). Kit needs to replace distant sections with spacers itself. The native list already measures changing row heights. Limit the ordinary live snapshot to 200 items for all agents, even for one long answer. The desktop asks for up to 200 more at a time, the mobile companion for 120. A capability in the chat head keeps the old numeric request available during an engine upgrade. Reconnecting to an answer that has disappeared returns to the live end.

- **Updates in a separate application** (27.12.2026). Only windows launched from the installed program have an update channel. Never check for builds from a trial. Keep the existing Herdr installation, layout and shortcuts untouched through install, rollback and removal. With no previous Herdr installation, explain how to open Native and where terminals get Core. The installed launcher changes versions with a relative link. Normal removal takes away the links and programs, keeping the journal and keys for later use. A full removal still waits for live hosts so it cannot erase their journal.

- **Compatible replacement** (27.12.2026). The command-line installer waits for idle agents unless explicitly given `--now`. A confirmed immediate update in the window can take over a live turn through the same protocol. A request to wait for idle always waits. Refuse an incompatible update until agents finish and windows close. Record trust in a custom repository and branch only after the person confirms the source. Require the digest and the release workflow's attestation even for a ZIP picked from disk.

- **Continuation boundaries** (27.12.2026). Only the window can choose a message and a paid speed. A child can be continued by the person even when it owes an answer. Its assignment stays in place. Validate the message ID and timestamp both before capturing its prefix and after writing it. A saved Kit view is always read-only. Keep the 14-day lifetime of a saved brief in the private engine home. A later handoff of identical text can extend it without replacing the file.

- **Indexing a long conversation** (27.12.2026). Request the prompt index after 220 ms on an ordinary visit. A Claude file with an uncounted prefix stays lazy until the person browses the rail or uses search. Reading gigabytes during a visit would cancel the benefit of opening only the tail. An imported Kit snapshot uses only the local copy. Its rail may navigate within the copy and cannot start another agent.

- **Buttons by the message field** (27.12.2026). Keep the order and icons of Kit. Make the agent mark beside the model a separate target so a single press still opens the agent list. Shorten both folder and branch names before they reach the shield. At less than 400 points use a 17-point opening question so the project name stays in view.

- **Trial history** (27.12.2026). Keep the optional reading copy outside the engine journal. This lets the owner move around existing conversations while the original agents continue working. Use local identifiers only, no original session keys, provider logins, input queues or resume commands. Read current history from a fixed point in time and label it in the window. Every saved entry should be reachable in the trial, including those past the normal search limit.

- **Outgoing questions and receipts** (27.12.2026). A closing prompt must lose all input on the first frame. Keep just its drawing for the 190 ms transition. Keep selections keyed by chat and request. Wait for the engine receipt before marking comments sent so that a withdrawn form or a refusal cannot lose them.

- **Connection pressure and recovery** (26.12.2026). Reserve at least half the descriptor allowance for the journal, agents and project tools. Each open client also costs two threads, so accept up to 96 at once. The window reconnects on its own. Replace an ACP session only when the agent lacks support or clearly reports it unavailable. A failed prompt may already have run.

- **ACP history and permissions** (26.12.2026). Only an explicit search starts history helpers for installed ACP agents, to keep opening the window cheap. Model discovery and search share each agent's helper. Edit freely grants only a single use, since a lasting grant could cover paths outside the project. Full access prefers a single use and falls back to a lasting option when it is the only one available.

- **Stage 3, the reasons in [architecture.md](architecture.md)** (25.12.2026):
  - The engine is a process beside the window, with one host process per agent: agents go on through a crash or an update of either.
  - A broken turn is recovered by replaying the numbered lines through the same bridge, not by a separate path.
  - One Codex process per chat, 27 MB each, where herdr-kit has one for all.
  - A journal in SQLite is the truth for chats opened here; the files of the agents are read only.
  - The native window grows beside the old one, which leaves the build in stage 6. First meant for `src/native/`; since 26.12.2026 a program of its own, `herdr-native` in `crates/desk`: so it can't meet the ordinary Herdr by mistake and builds in seconds.
  - **Superseded on 26.12.2026.** The original plan removed other mods along with the kit. The owner kept the other mods.
  - Telemetry and feedback of Herdr go; its updater is off, since it would bring Herdr's own builds.

- **Pins, names and “unread” belong to the engine, not to the window** (26.12.2026): every window and `kit` see the same list. What was closed last is the window's own, so each brings back what was closed in it.
- **Code is drawn in SF Mono on a Mac** (26.12.2026): Geist Mono breaks the budget of a frame, see [architecture.md](architecture.md#feed). Other systems have Geist Mono.
- **`--features bench` holds the hands and the stopwatch of the measurements** (25.12.2026, `src/drive.rs`): the window plays input into itself and answers with the time of every frame. The person's mouse stays theirs, and the ordinary build carries none of it.
- **The name `herdr-native` is a working one** (25.12.2026). The app gets its own before anything is given to other people.
- **The fork is public** (25.12.2026): GitHub makes a fork of a public repository public.
- **The budgets of memory and processor are set anew** (26.12.2026): 205 MB in place of 150, and work counted in instructions in place of 5 % of a core. The first were written before anything was measured; 101 MB of the memory are taken by macOS for any program that draws. The figures and the reasons: [architecture.md](architecture.md#budgets).
- **`release.yml` of Herdr is deleted here** (25.12.2026): it signs and publishes Herdr's own releases. When upstream changes it, the merge conflict is settled by deleting it again. This app gets its own release workflow at stage 6.
- **Changes and comments on the code** (26.12.2026):
  - Git, the watching of folders and the search are the engine's; the window itself reads a file it shows, in the background. So the phone gets the first three as well, and a large file does not cross a socket.
  - A branch made for a thread writes down what it began from as herdr-kit does, `branch.<name>.kit-base`: both apps count its commits alike.
  - A comment counts as sent once its message is given to the engine, whose journal loses none. When going back to a message is refused, its comments wait again.
  - Before sending, comments are looked for in the files for at most 400 ms; herdr-kit waits up to a second.
  - While an agent works and the field is empty, the round button stops it, also with comments waiting; Enter sends them.
- **Files** (26.12.2026):
  - A file that is linked in a conversation opens in the panel; its own app is one button away.
  - The keyboard goes to the message field when a file is closed: the tree itself never has it, so what is typed over it is for the agent.
  - The lines a link leads to stay selected while the keyboard is anywhere in the panel, also in the field of a comment.
- **Documents** (26.12.2026):
  - Word, PowerPoint and notebooks are read in Rust and drawn as a page of the app, as in herdr-kit: their words, tables and pictures, not their look on paper. A long one is not cut into portions of 200 blocks with a button: only what is on the screen is laid out, so all of it is there at once (`FI-90`).
  - `.doc`, `.rtf` and `.odt` go through `textutil` of macOS, which loses tables and lists on the way; herdr-kit has the same.
  - A database is opened by the SQLite inside the app, never for writing, and what takes longer than 10 s is not counted.
  - A table of a file that is edited shows the text as it is typed. Sizes in an archive are sorted by bytes.
  - A sound is played by `afplay`, else by `ffplay`: a decoder of our own would weigh more than it is worth here.
  - A document takes no comments: its lines are not lines of the file.
- **Input in local pages** (27.12.2026). Use WebKit’s isolated client world to identify the element at a real press and the time of a displayed video frame. The page has no reference to the handler. Rust chooses actions and draws menus, checks paths and writes files. Take a visible image from its existing pixels. If the origin disallows that, offer its address and never make a second request for it. A press between two video frames exports the earlier one.
- **Local page state** (27.12.2026). Each window keeps up to three live previews, as in Kit 0.19.1. Giving every checkout a browser would leave too many WebKit processes behind. The least recent hidden view goes first. A disk change offers a reload so a form survives a build. A change of address starts a fresh navigation. The page beneath a dialog may not take the keyboard from the draft.
- **Live pages, films and diagrams** (26.12.2026):
  - HTML files and films are drawn on macOS by the system's WebKit in a view beneath the window's own picture, not by an unseen Chrome that sends pictures, as in herdr-kit. There is nothing to install, a film is decoded by the system, and typing, selecting, lists and the pointer are those of the system. This is for files of the disk; a browser for sites and HTML in a reply stay out, as the owner decided on 24.12.2026.
  - Elsewhere a page offers to open in the browser and a film is shown in frames, until there is a view for Linux and Windows. herdr-kit shows both there when a Chromium is installed.
  - A page reads its checkout, or its own folder when it lies elsewhere, and nothing more of the disk; Chrome in herdr-kit lets it load any file. A link to a file that does not exist does nothing.
  - A download and a link both need a press within the last three seconds. Hiding the page clears the press.
  - A question of a page takes the keyboard only from the page itself, never from one who writes elsewhere.
  - A diagram that can't be drawn says why beside the name of its language, over its source.
- **The conversation** (26.12.2026):
  - On a move to another thread the one before stays on the screen until the next is ready, for at most 220 ms; herdr-kit clears the page first.
  - What stands beside the conversation is read 300 ms after the thread is opened, so a walk through the list reads nothing.
  - A long turn has no “Show earlier: N”: only what is on the screen is laid out, so all of it is there and nothing slides away. The same goes for a group of steps.
  - A plan stands open in its row, since it is there to be read; a press folds it.
- **The checks of this fork are a workflow of their own, `native.yml`** (26.12.2026), so that Herdr's `ci.yml` merges without conflicts. It runs `scripts/check-native` on macOS and Linux. The budgets of time and memory are checked with `--cost` on the owner's Mac before a commit: a shared runner is too uneven for a threshold in milliseconds.
- **A running thread keeps the task chooser** (26.12.2026). The current kit and CH-47 allow a task during a turn. In TH-61 only the handoff choices and continuing in a terminal have to wait. A launcher lock protects the conversation across an engine restart. Terminal launches use the existing side panel while main-list terminals are pending.
- **Native drawings and chat guides** (26.12.2026). Keep the HerdrKit visual vocabulary so earlier answers and the existing guide work unchanged. The fork uses its own Rust expression interpreter and paints points on a GPUI canvas to keep them out of text layout. Chart actions remain visible for discoverability. The cache holds 32 drawings per feed. The app ships the original MIT plugin as immutable application data, outside project and global skill discovery. A guide is offered only inside the chat that can draw and handle its commands.
- **Code font and density** (26.12.2026). Follow the terminal family in the integrated app until a separate choice is saved. Turn off contextual substitutions and kerning for fenced code to keep punctuation and coloured ranges aligned. Use a fixed-cell layout only for checked printable ASCII runs. This keeps the code benchmark inside its budget with the integrated default font. Dense charts reduce the path only, so a point can still be inspected even if its marker is absent.
- **Closing and resuming a thread** (26.12.2026). Check the turn at both presses and in the engine, which owns the host. One request stops and closes that turn. A later turn in another window needs its own confirmation. Batch changed rows on the existing 33 ms cadence and at saves. Limit the extra history on reconnect to four usual pages so an idle window cannot request a whole long journal by accident.
- **Engine diagnostics** (26.12.2026). Keep the native names `HERDR_NATIVE_HOME` and `engine.log` so that a separate installation never uses the mod’s journal. Name the engine command explicitly in the window and tests. The binary alone now gives the command list without opening a journal.
- **Phone access** (26.12.2026). Use the existing v2 gateway and companion. The fork gets a separate identity and starts with access off. Sharing the daily profile's identity could route its phones to a test engine or disclose chats without a new approval. Keep the computer name generic until the person sets it. An invitation lives only in memory and expires in ten minutes.

- **Moving the project list** (27.12.2026). Keep the demo and default import free of local project paths. A separate trial option copies the list into a new engine home. Project choices and folds belong to the requested setup. Active session identifiers and credentials could connect two engines to the same conversation and stay out.

- **First trial launch** (27.12.2026). Opening the local trial for inspection should not start a provider CLI just to discover old projects or ask for limits. Defer those two probes in the first trial window. Search and the limits button still request them. Keep the normal refresh behaviour for a returning user.

- **Motion in a virtual list** (27.12.2026). Only a contiguous change unfolds as a group. A replacement, reorder or different filter appears immediately. This keeps the list's interaction order unambiguous during pinning and mass updates. The moving part of a fold is limited to 900 points.

- **Folder refresh** (27.12.2026). Request a single refresh once a watcher is installed. There can be a gap between reading the tree and starting the subscription. Refreshing then lets the first view appear without waiting for recursive registration.

- **Task Kit in a trial** (27.12.2026). Provide the discovery path expected by the panel inside the private state directory. Point it at this bundle’s engine. The daily app's executable and session stay separate even when both apps are open.

- **Undo during close** (27.12.2026). Keep the agent of a closed, idle thread for 250 ms inside the existing pool of four. A second window can bring the same process back. A confirmed stop takes effect immediately. The native engine can stop and remove the named turn in one operation, so the mod's timed retries would only risk stopping a later turn.

- **Session names in search** (27.12.2026). Keep a name on the closed session header and defer reading its history. A pin can show that header before any record is read. Changing a name or pin should leave the running agent alone.

- **Agent terminals** (27.12.2026). Use the main page for the agent, like Kit, with one list row even when a plain shell is split beside it. Keep installers and sign-in on the right. Only the focused pane with the matching lease may take an unsubmitted draft.

- **Remote terminal pages** (27.12.2026). Only offer machines already connected to the selected Core. Group their terminals by machine. Keep paths out of local project choices, file lookups and clipboard actions for a local folder. The server chooses its own shell. A retry in the home directory is safe on the same machine after a definite failure to start in the last folder.
- **Draft targets** (27.12.2026). A terminal started directly with an agent can take a draft. The launcher replaces itself with the program for fresh sessions and holds the lease for resumed ones. A shell could get its prompt back between checking the foreground program and sending text. For an agent started by typing into a shell, keep the draft on the clipboard.
- **Accessibility and cached views** (27.12.2026). GPUI rebuilds a cached view when an assistive client is active. The cache lacks the nodes, hit bounds and action closures that AccessKit needs each frame. Keep the existing fast path when no client is present. Use the same command for a screen reader and for a mouse press. The adapter tests leave the system screen reader setting alone.

- **Window text** (27.12.2026). Keep the two languages together in typed constants. This makes a missing translation a build error, lets the palette search both languages and keeps rendering a label down to a language check. The engine speaks in protocol values. Agent instructions and the private command remain English.

- **Command feedback** (27.12.2026). Place the short stack from Herdr's toast mod above the Send row. A click dismisses just that notice, so a failed rename leaves the typed name in place. Keep an error next to the input when it needs a correction. While disconnected, invite the person to try a command again after the engine restarts. A delayed close would take away a thread they thought was still open.

- **Keyboard help** (27.12.2026). Keep the four Kit sections in the short list. Open the complete native key list in the same card with a Back button. The attached terminal and panels supply their current keys. Leave out bindings for upstream windows that this fork never mounts. Switch to a single scrollable column below 610 logical pixels so zoomed windows still show the command names.

- **Edits in flight** (27.12.2026). Keep an unfinished rewrite with its chat in memory. An old refusal must leave the current edit intact. Sending or cancelling the later edit reveals the earlier one. Keep the saved draft separate, so the next ordinary message cannot accidentally replace an old turn and a rewrite cannot go out as an ordinary message.

- **ACP copies and history** (27.12.2026). Only use a native fork for an unchanged whole session with one speaker. If the original continued, retell the local copy so a later message cannot enter it. Keep the first view of a quiet session in the journal until an action needs the whole history.

- **Large session files** (27.12.2026). Start with Kit’s 24 MiB tail. When an earlier item is needed, read up to the original end once and save the result with the tail in the native journal. This keeps a command and its result together across the boundary and avoids rereading the file for every search. An older view stays usable if the original file has disappeared.

- **Reply tables and pictures** (27.12.2026). Use the file viewer’s rows for tables in the conversation. Give the copy button its own room to preserve the rightmost heading. An image that arrived late can be tried again while it is on screen. Stop after three timeouts on one version so a stalled file system cannot keep spawning workers.

- **Setting up the phone** (27.12.2026). Use the same first-connection form as Kit. A single explicit action validates the address, saves it and starts the tunnel. Keep advanced configuration in the local CLI. The companion uses the phone’s language for its controls. The engine describes an agent’s actions, limits and permission choices in the desktop language so the two displays agree. Reuse the same Rust text catalog without a GUI dependency in the engine.

- **Mobile gallery** (27.12.2026). Restrict image links in generated Markdown to the thread’s folder. Tool pictures and explicit user attachments can also come from the engine’s other image locations. A phone chooses a picture from the shown messages by key. Following arbitrary absolute links in generated prose could hand unrelated files to a remote viewer. Use Rust to make the smaller first view on both desktop systems. Read the original in bounded chunks if a preview cannot be made.
- **Linux D-Bus compatibility** (27.12.2026). Carry Z1 from [the patch ledger](../../vendor/PATCHES.md#11-zbus-vendorzbus-base-5190) until the accessibility and portal libraries can both use a fixed release. They still require zbus 5.x. Removing them would break screen readers and desktop integration. Check both workspaces when removing Z1.
- **Saving a copy** (27.12.2026). Use the system save panel for the folder and name. Keep the no-overwrite rule even if the system accepted a name that already exists. The completion notice reveals the numbered copy. Keep file operations that may wait for a disk or a program off the window thread.

- **Messages for another agent** (27.12.2026). Require the labelled button to end the previous agent's work, including any remaining background jobs. Keep the queue visible and editable until the last job finishes. A shortcut in an empty field has no such authority, including after a restart, when the field may no longer name the pending agent.
- **Claude context** (27.12.2026). Use the same minimum version for local summaries as Kit. Ignore unknown and prerelease versions. Match the response against a recorded request and discard it after a change of message or model. Delayed reports cannot resize a new turn's meter.

- **Steering receipts** (27.12.2026). When an ACP reply is missing or unrecognised, mark the delivery uncertain and allow the next request. The agent may already have read the message. Automatically retrying after 20 seconds could run the same instruction twice.
- **Editing the queue** (27.12.2026). Wait for a receipt before putting a queued message into the field. Keep its original recipient, model, effort and attachments. A second window may be editing it or the agent may have taken it already. An unrelated draft for another agent never becomes part of that handover.
- **Chat commands** (27.12.2026). Match Kit 0.22.0 in the field and the menus. Local actions run only from the beginning of a message. After a delayed refusal, restore a command only in its original empty field. Prefixing someone's new text with a refused command could rename a thread or turn a message into an instruction to compact the context.
- **Session reset** (27.12.2026). A receipt for starting over belongs to the saved thread. A retry can arrive after a new answer, including after an engine crash. Use the same ID on retries and check both the turn and the session before accepting another request.
- **Measured feeds off screen** (27.12.2026). Keep the last eight scroll positions and layouts. Pause the wire subscription and clock when leaving a conversation. A selection resumes from the cached offset, subject to the same bounded range as a reconnect. Clients without a selected page retain independent watches.
- **Draft startup** (27.12.2026). Match Kit's 400 ms delay, four-minute renewal on activity and five-minute expiry. Include Codex in the native window because it also runs per chat here. A fresh request carries all five choices made in the field and the project directory.
- **Preparation outside the viewport** (27.12.2026). Match Kit at 1.6 screens of reserve and replenish below 0.6. Round both to a pixel so the exact boundary is stable in either direction. The first screen is always complete. Limit new work beyond it to twenty rows per pass, sharing the allowance between both edges. Within that limit keep the earlier 400 px immediately available for each wheel stroke. After 0.1 ms leave the rest of the reserve for the next frame. A measured row retains its exact height in the GPUI list until the content or width changes.
- **Reusing a drawn row** (28.12.2026). Keep entities only for rows of the two latest layouts. Use natural heights for new content. On a stream of words, pass the previous height to an unchanged row above the first edit. The framework can reuse its most recent frame if the bounds, style and clip still agree. Selectable text keeps its view identity between the two paths.
- **Scrolling the long answer** (28.12.2026). Only use the direct paragraph boundaries when every nonempty line starts with a letter. Inline formatting still belongs to the text renderer. An ambiguous line sends the open section through the full GFM parser. Retain the already drawn prefix between words even during a second draw. Use a slider’s own thumb, without a separate window-wide drag preview, and update it from its track across the whole gesture.
- **An unread part of a Markdown file** (28.12.2026). Allocate one line of scroll space per paragraph before layout. Replace its estimate with the measured height on the way. A wheel stroke can cover more than the prepared margin. Keep the existing behaviour for conversations, where an unmeasured page can consist of a single collapsed group.
- **Opening a short tail** (28.12.2026). Measure from the bottom at the width and height left by the panels and composer, before painting the first visible frame. Only ask for a prefix while the list still follows the end. Use separate 220 ms allowances for waiting for the engine and filling the screen. A last request made within the latter interval may itself take 220 ms. A failed read immediately shows the latest items and retry button. Keep large paragraphs in the same GPUI state through measurement and display. Wait for the text to be ready within the same allowance before treating a zero height as a request for older messages.
- **Reading large records** (28.12.2026). Scan a long line in 128 KiB chunks with enough overlap for the longest marker. If the first marker turns up after the first chunk, seek back and read the complete relevant record within the original file size. This keeps bookkeeping bounded without a size cutoff on real messages. Use the same reader for token totals and rewind points.

- **Reusing a drawing** (28.12.2026). Keep immutable blocks of a visual across input changes. Charge their full size against the expansion limit on every pass. Cache only the latest chart paths at their exact screen origin. After 6 ms spent building paths, finish the rest on later frames. Give all dense scatter points in a series the same winding so that overlapping hexagons stay filled.
- **Diagram layout and time limits** (28.12.2026). Route long arrows around intervening boxes and keep the labels of the selected node's links. Allow at most two Mermaid renderers. Count queue time in the eight seconds and keep a timed-out worker's place occupied until it returns, so a series of timeouts cannot multiply the number of busy cores.
- **Multiple pastes** (28.12.2026). Decode pictures in parallel and deliver them to the same draft in paste order. Discard a pending result after changing drafts, starting an edit or sending. A newer action still takes precedence for errors. On Linux read the host clipboard in the background only if the window received no offer. Bound the fallback to 32 MiB and three seconds. Use the same WSL path conversion for drops, the file button and the clipboard.
- **Connection lifetime** (28.12.2026). Every local caller, including the phone bridge and maintenance, supplies the current profile's private first line before any request. A profile holds the engine lock before replacing its key. Reject incomplete, stale and HTTP introductions without a reply. This does not isolate programs that can already read the profile.
- **Ending work** (28.12.2026). Give the explicit stop command its own request. It first saves the journal, then drains the hosts, saves their last words and confirms. Leave and compatible upgrades keep running agents. A window that stays open can start the engine again. A missing host during recovery has its own localized error. The engine cannot infer whether an unacknowledged message reached a provider.
