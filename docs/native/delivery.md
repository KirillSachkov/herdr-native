# Nine tickets for Herdr Native

[Issues](https://github.com/KirillSachkov/herdr-native/issues) hold scope, status and order. This page keeps sources, evidence and acceptance cases.

The unit of delivery is a working user flow. [Parity](parity.md) keeps the detailed Kit cases and test names. [Features](research/features.md) records the additions from other applications. A ticket can need both implementation and verification.

Read [Orca](research/orca.md) for session recovery in [#1](#agents), [bb](research/bb.md) for child notifications in [#7](#conversations) and [T3 Code](research/t3code.md) for file checkpoints in [#8](#review). The ticket sections link to the specific source files and revisions.

## Delivery by ticket

[Agents, sessions and kit commands](#agents) · [Navigation, settings and accessibility](#window) · [Phone and remote projects](#remote) · [Files, HTML and video](#pages) · [Windows and WSL](#windows) · [Performance and diagnostics](#performance) · [Acting on several conversations](#conversations) · [Review and restore by turn](#review) · [Updates and the separate trial](#trial)

## Baseline

28.12.2026, [Native ba0792f](https://github.com/KirillSachkov/herdr-native/commit/ba0792f06ab6d71c2cda75fbd5b9909f0f6e92e0) and [Kit 0.22.1](https://github.com/KirillSachkov/herdr-kit/tree/2979811fe7797f4e63174f184c707c1cb63850b3). The 32 commits since Kit 0.14.0 include mobile pictures and pairing, live file previews, history navigation, context and slash commands. The ledger at this baseline has 1,197 verified behaviours, 310 partially implemented or awaiting evidence and 35 without a test here. These are test cases. The ticket sections group them by user task.

| What runs | Evidence at the baseline | What the evidence leaves open |
| --- | --- | --- |
| Rust engine, journal, recovery, agents and child threads | Stand-ins for all 16 profiles. Claude Code and Codex each ran live in stage 4. Queue, questions, agent changes and handoff have regression tests | Concurrent watches failed in [Linux CI](https://github.com/KirillSachkov/herdr-native/actions/runs/52229026226). A stand-in cannot prove a current provider login |
| GPUI conversations, files, diffs, terminal, keys and optional panels | Light and dark window tests, real isolated Core shells, 762 app tests and release budgets in the [journal](plan-archive.md#journal) | Large zoom, desktop accessibility clients, panel workflows and device-specific controls |
| WebKit on Mac, companion and updater | Local pages, simulated camera in the companion, local upgrade and rollback | Linux and Windows pages, physical phone, signed public download and native Windows runtime |

**Source update of 28.12.2026** – [Kit 0.23.0](https://github.com/KirillSachkov/herdr-kit/tree/89fb043aebce6fcac42a947766b7d8710bc76cc5) changes how runs of steps collapse, keeps failed retries reachable, separates commands from output and preserves reading position across streaming and navigation. The [0.23.1 revision](https://github.com/KirillSachkov/herdr-kit/tree/3fad4fe8c2d7274e0f1caa80c0284ab5d9396ae5) supersedes the summary of failures. Open the group to see failed steps. Errors that stop the agent remain visible. Both revisions and the 0.22.2 tail fixes are covered by #7. The [0.23.2 companion](https://github.com/KirillSachkov/herdr-kit/tree/98207c2e2170d1381e7454fcb961d9475448f9ed) extends the same rule to the phone in #3. A separately hosted older companion keeps its own presentation until updated. [Kit 0.23.3](https://github.com/KirillSachkov/herdr-kit/tree/a8d7775) guards against interrupted JavaScript callbacks. Native has a private reader per connection and a synchronous GPUI row. The same visible recovery is covered by #1 and #7.

### Recovering a send in Kit 0.24.1

The [0.24.1 change](https://github.com/KirillSachkov/herdr-kit/compare/c8e3ab5...eb47756) belongs to the existing tickets. The [0.24.2 release](https://github.com/KirillSachkov/herdr-kit/tree/70b9f80829a1e4df90459c6350ef1f1a2c809cf7) carries these same fixes. Its engine, mod, companion and tests are identical. These cases exercise the original acceptance criteria.

| Ticket | What to reproduce | Pass condition |
| --- | --- | --- |
| [#1](#agents) | Drop the connection before and after acceptance, interrupt a reply, restart the engine, lose an answer to a status read, or leave a connected peer silent | Only the original request may change the chat. Each window can ask about its own operation. Report a refusal or an unknown outcome within a bounded wait. A lost acknowledgement must never repeat an action or report another window’s answer as one’s own |
| [#2](#window) | Switch pages while opening or paging, lose a read, remove a row during an update and draw a broken visual | Keep the anchor and draft, offer a retry and discard late data after a newer jump. Show the source when a visual cannot be drawn. Other blocks and commands remain usable |
| [#7](#conversations) | Edit the queue from another window. Leave a page after a command or the last answer of a multi-part question. Return after refusal | A cancelled entry stays out. The original page recovers words and files. Earlier choices and ticks survive on the same question. A replacement question inherits no answers. Never merge a command into later typing |

[Desktop receipts](architecture.md#confirming-a-desktop-action) let a window check a submission after a lost reply. The engine can say it accepted the action even if the queue has since changed. A refusal and an unknown outcome remain distinct. The person can edit the returned words and decide whether to try again. [Answers across pages](architecture.md#answers-across-pages) stay with their original form. A delayed permission response must never grant a future request that reuses the same number.

### Checks across components

The [comparison](research/features.md) selects 81 capabilities in priorities 1–3. The nine tickets include them. These checks cover cases where each component can pass on its own.

| Ticket | What to reproduce | Pass condition |
| --- | --- | --- |
| [#1](#agents) · [#7](#conversations) | Submit two messages to a new chat. Change agent while waiting. Refuse the sends, retry once and restart. Try both a surviving thread and an empty one missing after restart | Only the intended agent can recover the messages, in order, with later edits and attachments. A successful send disappears from the returned drafts. A restart never repeats a send |
| [#7](#conversations) | Open two chats, change focus and narrow the window. Keep replying in the background | Both visible chats update. Only hidden chats pause. Returning to a cached chat marks the first new answer, including a change that arrives with the first snapshot |
| [#2](#window) · [#4](#pages) · [#7](#conversations) | Move a conversation to a separate window. Edit a file, review a repository group and leave a question open | Edits survive closing and reopening the separate window. Changes follows the selected repository. Alerts respect which conversation or parent the active window actually displays |
| [#7](#conversations) | Send a command result with a unique line in the middle through each adapter. Expand the result and copy it during the command and after completion | The collapsed card keeps a short preview. Opening and copying a result includes the middle. An empty final value preserves the preceding stream. A nonempty replacement supersedes it once. If the full text is unavailable, the window says so. A collapsed live command keeps a progress line without streaming the entire result to the window |
| [#8](#review) | Change a file between preview and confirmation | The change survives and the warning about the blocked file stays visible after the list refreshes |
| [#9](#trial) | Install a local update and roll back with an existing Core shell | The same shell still accepts input and retains its state throughout. The original conversation also survives |

## Agents

[#1](https://github.com/KirillSachkov/herdr-native/issues/1) · Agents, sessions and kit commands (29.12.2026)

- Verified – 16 profiles with stand-ins, concurrent clients, crash recovery, shared Codex startup and manual limit resets.
- Outside that check – Account-specific logins and a real redemption remain outside the test profile.

**1 · AG, BG, CH, EN, KI, LI, PC, SW.** The current host isolates each agent. Reconcile ownership before resuming, as in [Orca](https://github.com/stablyai/orca/blob/e7cfc802078d93036a51f4c7a35922b5e760a93f/src/main/native-chat/agent-session-wire/recovery/structured-agent-session-restart-reconcile.ts#L1-L43). Check the shared Codex lifecycle against Kit `src/codex.rs`, including leaving one thread while another streams. Exercise credentials with stand-ins, commands with spaces, file selection, limits and failure messages. Verify two subscribers with interleaved snapshots, deltas, late replies and a restart. No action may reach the wrong session or run twice.

The profile tests now pin launch, login, resume, advertised access and compaction for each of the fourteen ACP adapters. A preferred program can disappear, leave an unknown ID in an older chat and return. Installation stays a separate choice and an intervening refresh returns the keyboard to Back. Local fixtures cover both OpenCode configuration formats and inherited Copilot settings. These checks use stand-ins and do not authenticate to providers.

The fork shares history and limit reads. A [shared Codex server](architecture.md#sharing-the-codex-server) can also serve active chats on Mac and Linux. Each keeps independent receipts, including simultaneous questions with the same ID. The default still isolates agent failures. On restart a verified open host keeps its turn while a closed host retires with its commands. The [optional stop policy](architecture.md#surviving-a-restart) also ends verified open agents after a crash. It preserves partial answers and holds drafts for review. The [idle comparison](architecture.md#idle-agents-and-helpers) uses stand-ins.

[Kit 0.24.0](https://github.com/KirillSachkov/herdr-kit/tree/c8e3ab5e756827ae6fbc82dcdd583a6bdc908a5d) adds compact limits, seven daily bars per agent and [manual resets](architecture.md#manual-plan-resets). Open Limits from the sidebar. Refresh and the 0% switch only ask for data. Claude opens its usage page on request. Codex shows the reported balance. A count without an account or credit identifier is read-only. Using a reset requires a fresh confirmation. A stale confirmation does nothing. Two simultaneous confirmations, a lost response and a crash after a charge were tested with a stand-in. Real balances remain untouched.

## Window

[#2](https://github.com/KirillSachkov/herdr-native/issues/2) · Navigation, settings and accessibility (29.12.2026)

- Verified – Both themes, 300% zoom, bilingual search, project settings, platform actions and GNOME Orca announcements.
- Outside that check – VoiceOver, NVDA and third-party panels.

**2 · TH, SE, PR, LO, FO, MO, KE, LA, TB, TE, NO.** Apply project edits in order through stale replies and reconnects. Bound search on first open, keep every imported conversation reachable and allow the last item in a short window at high zoom. Check panel motion against Kit `chat.js`, terminal-only projects and keyboard and AccessKit actions for every setting. Click through both themes with and without the three independent tools. Confirm that focus, scroll, the active thread and its draft survive switching tabs.

At 560×420 and 300% content zoom the sidebar used to leave under seven logical pixels for the conversation. Below 360 logical pixels it opens over the conversation on demand. Widening the window restores the saved arrangement. The last project, the 60th search result, rename, the shortcut sheet, Reset and Send are reachable with the mouse.

Choose in-app or system notifications. Quiet mode suppresses sound and notices for one conversation without clearing unread items or a pending question. The Dock count on macOS combines terminal agents and chats. Window and app tests use stand-ins for the operating system.

Search in Settings accepts both languages at once, including descriptions of the list layouts, the size controls, the default editor and the system language. Choosing a result returns to the intact draft.

The keyboard shortcut editor in Settings covers built-in actions and installed tabs. A conflict names the previous action before moving the key. Send, Send now, New line, Stop, input history and chat navigation have separate assignments. A send binding only fires in the message field. Reset inherits the current defaults. A concurrent file edit prompts a reload. Search understands both interface languages. Each local project can override the send key, Markdown preview and diff layout for its own worktrees.

The [Tools panel](architecture.md#known-tools) lists the commands, skills and MCP states already reported for this folder. Search and copy run locally, without connecting to a provider.

The Linux test window now accepts text and opens Settings through a real AT-SPI client. GNOME Orca announced the search field, the selected editor and the restored draft through Speech Dispatcher in both themes. Tests cover two languages, screen coordinates after resize and reconnect, both themes, and reduced motion from the portal. On Mac, AppKit read the draft field and opened Settings in both themes. [Windows UI Automation](https://github.com/KirillSachkov/herdr-native/actions/runs/52296404847/job/161732183739) found the message field, invoked Settings and read its search field from a hidden GPUI window in both themes. At 560 × 420 with 250% zoom, the list starts closed. An accessibility client must invoke Show the list before opening Settings. AppKit in release and [Windows UI Automation](https://github.com/KirillSachkov/herdr-native/actions/runs/52315042893/job/161795333723) completed both layouts in both themes. VoiceOver and NVDA still need a desktop check.

## Remote

[#3](https://github.com/KirillSachkov/herdr-native/issues/3) · Phone and remote projects (29.12.2026)

- Verified – Reconnection, isolated SSH, desktop colours, camera fixture, installed Linux app and offline launch.
- Outside that check – Phone installation, physical camera, safe areas and a deployed server.

**3 · MB and remote projects.** Compare Kit `mobile/{computer,server,tunnel}.js` with `engine/src/phone`. Keep paired connections and older local preview, key-file and tunnel paths separate from the daily profile. Check late model catalogues, duplicate computers, slow readers, idle connections and reconnects with two clients on loopback. Route a remote command, file, search and diff by machine as well as path. Use identical paths on two test machines and disconnect during a request. No fallback to a local write. Record physical camera, installed phone and TLS checks separately.

The Xvfb test caught a missed change when a custom palette was edited without switching themes. Native profile changes now reach the phone theme stream on Linux, including an atomic save. A partially written theme keeps the previous colours. On Mac, changing the appearance of a single hidden window twice per theme reached the same phone palette stream. Simulated phone insets exposed a gallery button reaching 33 px past the usable area in landscape and a spinner left running under Reduce Motion. Both corrections are in the served stylesheet. A second test on Linux changes GNOME Settings in an isolated dconf database. Both desktop portal signals, the GPUI pixel and the outgoing palette changed in 33–66 ms on Xvfb. This measures the desktop path, before network delivery. A client that skipped releases could also open a stale page without network access. The served worker now asks for its own cache only. Chromium loaded the current shell after the local server stopped, with two older versions and a separate application cached at the same origin. A separate [installation test](../../scripts/test-native-phone-app) installed the companion in Chromium 156 on Linux, selected Open as window and verified the desktop launcher, application icon and new window. Two cold starts with the preview stopped restored the last theme, loaded both icons and accepted a mouse change of theme. This checks desktop installation only. The [simulator check](../../scripts/test-native-phone-ios) uses a fresh iPhone, the actual Native preview, a pinned companion, and a local test-only observer in the served app.js. It requires taps and changes of appearance independently in Safari and the installed site, checks the gallery in landscape under Reduce Motion and waits for a new page after loss of access to the shell. The observer passed in installed Chromium with a 393 × 852 viewport and with a 393 × 793 viewport below a simulated status bar on the same screen. Physical home-screen installation and system insets remain unverified.

[Chats over SSH](architecture.md#chats-over-ssh) extends this ticket to another desktop. Use the existing SSH trust and installed Native command. The message field stays local to the selected host and chat. Changing machines, losing an acknowledgement and changing the question have mouse regressions. The isolated SSH test exercises a real connection through a launcher to its own engine, including a forced disconnection. External hosts and provider credentials stay out of these checks.

## Pages

[#4](https://github.com/KirillSachkov/herdr-native/issues/4) · Files, HTML and video (29.12.2026)

- Verified – WebKit, Chromium on Linux and Windows, local movies and large documents.
- Outside that check – Check preferred files and the installed codecs.

**4 · FI, CG, VI, PE-32–34, WI-15.** Keep WebKit on Mac. Feed GPUI from an isolated installed Chromium on Linux and Windows for local HTML and video. Compare Kit `src/web.rs` and `page.js`. Bound browser work and merge adjacent moves and wheel input without crossing a press or key. Verify zoom, focus, editing, controls, links and clipboard, switching to source, hiding, reloading and closing. A missing or stalled browser leaves a usable panel with retry and an external-open action. Test the document root boundary and profile cleanup. Quit while a confirmation is open. Repeat immediately after closing the last page and while a replacement is opening. A normal quit should remove its private profiles in all three cases. The [shutdown wait](architecture.md#beside-the-conversation) is bounded.

An isolated installed browser now passes the actual pipe, input, video, clipboard and profile cleanup tests on Linux and [Windows Server 2022](https://github.com/KirillSachkov/herdr-native/actions/runs/52254797896/job/161594266753). The Windows run used Chrome 159. The macOS default remains WebKit. Both backends now handle live HTM and XHTML, in-page choices and a copy button. Cut and copy to the general Mac pasteboard passed on a [disposable hosted Mac](https://github.com/KirillSachkov/herdr-native/actions/runs/52263999319/job/161624518711). A rejected video gets [one local conversion](architecture.md#switching-between-previews) before the frame fallback.

## Windows

[#5](https://github.com/KirillSachkov/herdr-native/issues/5) · Windows and WSL (29.12.2026)

- Verified – GPUI and agents on x64 and ARM64, WSL1 files, clipboard, Explorer and hidden launches.
- Outside that check – ARM64 PowerShell, Explorer from WSL and Windows 10.

**5 · WI except WI-15.** Replace Unix assumptions in client transport, process ownership and update layout. Follow Kit `docs/windows.md`, `src/kin_windows.rs` and `src/windows.rs`. Check paths with both separators, shares, Unicode and spaces, PowerShell, WSL image transfer, installed executables, shortcuts and opening the selected file. Distinguish x64 and ARM64 compilation from a running Native build. Verify no extra console, orphaned jobs or replacement of a busy executable on update and rollback.

The Windows run also checks a conflicting WSL profile before entering a distribution. The [Windows Server x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52302279481/job/161751853119) run opened both GPUI windows with an engine and exercised Control shortcuts and an imported binding. UI Automation invoked Settings in both themes and read back its search field. On Windows Server the installer, Cyrillic paths with spaces, import, native PowerShell continuation and the agent job with a hidden helper passed. The system clipboard returned two paths and the expected pixels. On both [Windows x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52310645519/job/161780093337) and [ARM64](https://github.com/KirillSachkov/herdr-native/actions/runs/52310645519/job/161780093356) the engine restarted, found the correct port and stopped only the confirmed large command. A separate job-membership test counted console hosts as agent commands. After filtering the hosts, the job ownership, port and restart checks passed on [x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52315042961/job/161795014536) and [ARM64](https://github.com/KirillSachkov/herdr-native/actions/runs/52315042961/job/161795014019). Explorer selected the exact local file in a fresh window. On a [private Windows desktop](https://github.com/KirillSachkov/herdr-native/actions/runs/52319198811/job/161809270166) the control console appeared. Git, a stand-in, the engine and the installed browser opened no visible window. The [Windows Server x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52319198761/job/161809269790) run passed the connector and clipboard tests in a disposable WSL1 guest. An agent in the guest received file references and a bitmap under both `/mnt` and `/volumes` and answered each time. The connector switched its temporary profile back to Windows. The test unregistered only its own distribution.

[Windows 11 ARM64](https://github.com/KirillSachkov/herdr-native/actions/runs/52319198761/job/161809269785) ran the desktop and engine in both themes. Four UI Automation cases, native clipboard, package installation and rollback passed. The two simultaneous Windows PowerShell tests stopped at their deadlines. CI now measures that shell first and requires both exact tests to pass one at a time, [120 s each](decisions.md). An empty test run now fails the check. Windows 10 and a physical desktop remain unverified.

## Performance

[#6](https://github.com/KirillSachkov/herdr-native/issues/6) · Performance and diagnostics (29.12.2026)

- Verified – 1,000 sessions, 20 projects, streaming, search, frame costs and diagnostic exports.
- Outside that check – Recheck the final build against the same budgets.

**6 · DG and remaining PE.** Exercise 1,000 sessions, 20 projects and a 4,000-item conversation in a disposable home. Measure idle and busy agent trees, per-component stalls, memory, disk, search and rendering. Include a repeatable comparison of recorded transitions for blank frames, jumps and reversals. Verify with a deliberate regression and a clean run. Keep [budgets](architecture.md#budgets) unchanged. Record command, machine, build and results.

While an answer streams, scroll in both directions. Change sidebar labels and pins from a second window. The same row must still accept selection, copy and clicks even if the previous frame reused the entire feed. The [three-frame tests](../../crates/feed/tests/window/retained.rs) cover cases where stale coordinates lost a click or crashed the window.

[Protocol samples](architecture.md#protocol-samples) are opt-in. The diagnostic command can compare bridge events across builds offline. Verify filters with invented paths, prompts, keys, IDs and error output before exporting.

[Storage](architecture.md#storage-in-settings) measures the profile on request. Deletion requires confirmation and only applies to known stale previews or a downloaded update that is still unqueued. Tests cover a new view of a file after confirmation, concurrent conversion, linked directories, a changed ZIP and preserving rollback.

## Conversations

[#7](https://github.com/KirillSachkov/herdr-native/issues/7) · Acting on several conversations (29.12.2026)

- Verified – Two conversations, inbox, questions, delayed sends and multiple windows.
- Outside that check – Recheck the combined build with long history.

**7 · CF, CO, QU, QP and accepted additions to Agents, Composer, Feed, Threads and The app.** Search and outline already navigate unloaded history. Bring questions and replies together, show what blocks a queued message and resume interrupted work explicitly. Keep drafts and permissions independent across two visible conversations. Group child notices without losing a failure, following [bb](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/apps/server/src/services/threads/child-thread-notifications.ts#L95-L119). Verify stale responses, side questions, paste, quotes, history, agent configuration and notice controls. Use the priority 3 rows for follow-on composing, multi-thread, settings and agent controls.

The inbox, queue explanations and two visible conversations passed the window checks in both themes. The Kit 0.23 feed passed both themes through 5,000 turns. Child notifications now group by parent, with a separate link and error state per child. The window can now review interrupted turns before continuing, quote a selection, return a completed side answer or append the original prompt with Alt+Enter. The shortcut searches this chat. A separate palette action finds the latest 60 matching prompts across open and closed local chats. Only a click or Enter fetches the full words for the draft, without attachments.

[Private forms](architecture.md#private-forms) accept up to eight names from the agent. A separate confirmation creates a new plaintext file outside the checkout. The agent gets the list of names.

Eligible local free-text questions have [their own attachment controls](architecture.md#answering-with-files). The agent receives paths. An ordinary message with a file in its draft stays independent of the question.

The Rename dialog offers [a title suggestion](architecture.md#title-suggestions) for local threads. Review or edit the excerpt, instructions and model before sending. Accept the result separately. A concurrent rename invalidates it.

[Usage by model](architecture.md#usage-by-model) in Limits separates charges recorded by the agent from local estimates. Choose a model under Claude or Codex for its last seven days. Missing prices remain visible.

In Limits, choose how many agents may start work together or pause new turns. The [waiting order](architecture.md#work-and-plan-limits) survives a restart. The limit applies across all windows of this engine. An active turn can finish, accept a reply or be stopped.

The [queue](architecture.md#holding-and-combining-messages) lets a person combine waiting prompts, opt into five seconds to undo or choose a local date and time. One draft for a new or idle chat can also wait for a particular active turn in a second local conversation. Only the matching successful result releases it. A failure, stop or restart before confirmation leaves it for manual review. The engine asks again after a missed deadline. If an attachment changes, disappears or gets replaced while the draft waits, take it back to review the new file. A scheduled prompt keeps its destination, settings, profile and file checks until the agent host accepts it, including time queued for a slot. A retry from a second window cannot restore a cancelled timer after other queue edits. The tray marks the scheduled entry. It can be taken back, but cannot be merged into another prompt.

An optional switch draws common LaTeX expressions in replies and Markdown previews. Like [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/appearance.md#L19-L25), the initial setting is off. Copying preserves the delimiters. The native parser handles fractions, roots, Greek letters and scripts with bounded depth. Unsupported syntax, matrices and macros stay as source. Code blocks, prices and the composer keep their normal display.

Use the goal button in an active Codex thread to inspect a goal or explicitly set, pause, resume or clear one. Starting and resuming can spend tokens. An optional budget applies to that goal. OpenCode and Grok can report a goal. A Claude suggestion can fill an empty composer on click. All are [provider features](architecture.md#goals-and-suggested-prompts).

Send a plain draft to several selected conversations or start one new read-only chat per model. The review shows each project, agent and access level. Every recipient has its own receipt and undo interval. A missed receipt calls for checking that thread before trying again. Compare any two results in the main window. See [bb bulk replies](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/plugins/bulk-reply/PLUGIN_OVERVIEW.md#L3) and [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/thread-sidebar.md#L25-L29).

Open a thread in its own window from the context menu. It shares the engine and keeps a separate draft, Files and Changes. Reopen the same window to resume an unsaved file, even after reopening the thread itself. If the thread is gone, choose Closed window drafts in Files in the same project. From file search, Tab reaches Closed window drafts. Enter opens the list. Use the arrows, Home or End to pick a draft and Enter to open it. Tab moves among the actions. Confirming a discard starts on Cancel. Restore brings the edit into a clean text editor. Copy edits also works if the file is missing, binary or now a folder. Discard edits asks for confirmation and leaves the project file intact. If the main window saved the file meanwhile, the editor asks which version to keep. A draft also protects that path from restoring a turn after the editor closes. Return to the main window explicitly or close the extra one without stopping its agent. See [Orca’s windows](https://github.com/stablyai/orca/blob/e7cfc802078d93036a51f4c7a35922b5e760a93f/docs/site/content/docs/model/tabs-panes-splits.mdx#L27-L29) and [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/thread-sidebar.md#L138).

Leaving an unsent copy in the main window keeps it while another window shows it or holds a draft. Closing the extra window leaves the thread open. A confirmed Close Thread on that copy discards only the requesting window’s current message. After a disconnect, the window checks its [receipt](architecture.md#confirming-a-desktop-action). An outdated click cannot close a new conversation under the same ID. This includes a context menu opened before a second client closed and reopened the same conversation. A first message also checks the creation request. If another window took the same ID, the new thread receives no part of the draft. If another client closed the unsent copy or an empty thread disappeared before its first send, open New in the same project with the original agent and choose Restore saved draft. Swap with saved draft cycles through the available messages, including the text you started on New. Once the copy has a first message, its drafts belong to that thread when it reopens. Answers and review notes stay with their original task.

[Multiple repositories](architecture.md#one-thread-with-several-repositories) creates a separate checkout per repository from its current commit. Review the folders and branches before creating them. The agent sees one parent folder. Files and Changes can select a member independently of the thread.

When starting a conversation, choose [No project](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/thread-sidebar.md#L17-L23) for a fresh local folder. Its files stay in the profile after the chat closes. Turn it into a project from the thread menu to keep using it. Other new chats do not inherit that folder.

Returning to an older conversation preserves the row and its vertical offset even after opening eight other chats. After releasing the view the window keeps only the last 128 positions. Scrolling, paging or sending before history arrives cancels the return.

For manual groups, choose Manual under Groups or Arrange thread in a thread’s menu. A child moves with its parent. Switching back restores the previous grouping. See the [T3 Code sidebar](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/thread-sidebar.md#L42-L60) and [bb list](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/plugins/thread-list/PLUGIN_OVERVIEW.md#L5-L11).

A delegated task takes the most capable supported access level within the caller’s limit. A Plan assignment to an agent with no read-only mode is refused. Repeating an assignment checks both conversations again. For [model mentions](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/docs/user/composer.md#L197), type `@model` or `@model:agent` and review the access level. Accepting inserts an editable instruction into the draft. Sending it may cause the current agent to start a billable task.

A child can now [return a checked object](architecture.md#an-assignment-with-a-structured-answer) through the private command. Tests exercise a correction, a duplicate, a restart, a follow-up and a failed answer.

The composer inserts references to files, open threads and review comments at the cursor. An explicit button quotes only the selection in the side terminal. The text remains editable and a long selection becomes an attachment. A reference cannot silently send an unchecked review comment. A long paste replacing the reference also removes the attached quote. Both the main and separate windows can paste text and pictures. Each keeps its own draft and pending selections.

Right-click an idle chat to export the conversation. Use Storage in Settings to [import a copy](architecture.md#portable-conversations) for reading and search. Delete imported copy frees a slot after confirmation. The source and a running agent stay independent. The text may contain secrets. Review it before sharing.

Put a draft aside and bring it back or swap it with a new one. The recipient, folder, thread, files, references and selection survive a restart. Choose Enter or Command/Ctrl+Enter in Settings. Suggestions, steering a running turn and plain line breaks stay distinct.

A picture in the draft can take arrows and boxes. Accepting the separate PNG keeps the original file unchanged. The system can also offer one window for a screenshot. Windows requires a manual paste. The [capture checks](architecture.md#annotating-a-picture) used a substitute for the system picker.

Two independent settings style Markdown in a draft and keep the beginning of a long final answer in view. Both start off. Tests cover a selection, undo, input composition, file references, folded steps, tables, code, manual scrolling and reconnection.

The [thread ports](architecture.md#ports-of-local-commands) action lists the numbers for a local chat on macOS, Linux and Windows. Windows relies on the original launch of its local agent and skips WSL. Tests cover a server still listening after the reply, an unrelated process, a second client, a disconnected window and a later turn.

The limits menu now offers [optional controls](architecture.md#work-and-plan-limits) for sleep on macOS, large local commands on macOS, Linux and Windows, and a one-time continuation at a known reset. None is automatic on a fresh profile.

Choose [Update via terminal](architecture.md#agent-updates) in the model menu to inspect an installed CLI. Approval is local to the terminal. Unrecognised installs remain with their original installer.

An agent can have its own executable, literal arguments, environment variable names and additional models. Changes take effect on the next launch. Tests covered new and running processes, a missing executable, a discarded catalogue and concurrent edits from another window.

## Review

[#8](https://github.com/KirillSachkov/herdr-native/issues/8) · Review and restore by turn (29.12.2026)

- Verified – Turn diffs, conflicts, restore, undo and a separate thread with earlier files.
- Outside that check – Check the review flow on a disposable working tree.

**8 · WT and accepted file, project, workspace and review additions.** Preserve the tested diff and comment flows. Capture each turn independently of the visible reply, as in [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/apps/server/src/orchestration-v2/CheckpointCaptureService.ts#L24-L63). Offer per-turn changes, search and viewed marks. Preview restore, protect later edits, keep the index and branch untouched and retain a way back. Check renamed and large files, conflicts, failed captures, worktree setup and restore, project commands and review after a restart.

Project actions, explicit file preparation and putting a linked checkout away and back passed both window themes and a real isolated Core. Archiving preserves the full directory on the same volume, including ignored files. It does not reclaim disk space. The [turn history](architecture.md#changes-by-turn) also works without archiving. Search reads unopened files, a viewed mark follows the exact version, and restore and undo both require a fresh preview. Checks covered a queued turn, a crash while the chat was hidden, a dirty index, a later edit, a different branch and a draft in Files. A partial or overlapping capture cannot be restored.

Right-click a delivered prompt or finished answer to [go back with files](architecture.md#go-back-with-files). The preview describes the impact on the shared checkout. The original conversation keeps the full history and a single undo entry for all affected turns.

The editor compares the current, base and incoming versions in three columns or individual panes. A choice applies to the block at the caret and supports Undo. An explicit Save changes the file, leaving Git staging to the person. See [conflict navigation in Orca](research/orca.md).

Open with keeps the system picker. An optional [preferred editor](architecture.md#file-actions) adds a separate local action. The editor runs only on a file click after a fresh path and setting check.

[Ask for a review](architecture.md#asking-for-a-review) in Changes or open a question in the conflict editor. A separate action asks for a reading order and steps through this comparison. These actions require the checkout in Changes to match the agent’s working folder. Both leave an editable draft. Tests use a stand-in for Codex, synthetic replies and previously saved edits.

## Trial

[#9](https://github.com/KirillSachkov/herdr-native/issues/9) · Updates and the separate trial (29.12.2026)

- Verified – Local installation, rollback, imported history, file, shell, panel and draft after restart.
- Outside that check – Run a fresh isolated build. A public download needs separate approval.

**9 · UP and integrated delivery.** Follow [updates](updates.md) and [the trial procedure](architecture.md#temporary-mac-trial-with-local-agents). Test update and rollback beside live stand-ins. Run the separate Mac build with imported settings, projects, optional panels and a local read-only copy of history. Check search, a fresh thread, files, split terminals, panel switching and reopening. Keep credentials, running sessions and the daily application untouched. Public release and installation require separate approval.

The [read-only copy](architecture.md#temporary-mac-trial-with-local-agents) preserves displayed text across changes of the Codex record format. A rollback in the source removes the withdrawn turns from the copy. A second real turn with the same words stays visible. A rollout ID must never put one conversation under another. Check ordinary, archived, compressed, ambiguous and truncated records with synthetic transcripts.

On Mac and Linux the GPUI test window opens a copied conversation, searches closed ones, sends in a fresh thread and reads a file. Toggling a separate panel keeps a draft through a restart. In the integrated Linux window all three installed views opened in both themes against isolated helpers with sample data. `scripts/test-native-terminal --desktop` tests each theme with fake data and an actual engine. `scripts/test-native-terminal` separately checks real local shells.

The [local update check](updates.md) also has a `--core` mode for Unix. The same terminal must accept a new command while a question is open, after the update, after the answer, after the rollback and after switching forward again.

Local packages passed upgrade, rollback and reinstallation on macOS and Linux ARM64. The running agent kept its question through an explicit update. Rollback waited for the answer. The journal, keys, theme and latest layout survived a second update. These runs used a stand-in and local distribution metadata. The same package test uses the [Intel macOS 26 image](https://github.com/actions/runner-images/blob/main/images/macos/macos-26-Readme.md) independently of the Apple Silicon queue. The iPhone Simulator check waits for an Apple Silicon runner, [Intel is too slow for it](decisions.md). [Linux x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52305851403/job/161763879641) and [Windows x64](https://github.com/KirillSachkov/herdr-native/actions/runs/52305851403/job/161763879709) also switched between two locally built packages. A trial now defers automatic probes on every launch. The window searches the imported copy even when the index cannot be read. Titles, folder names and message text can be private.

## Evidence

Every changed behaviour needs a regression test. Visible changes also need mouse checks in light and dark windows. Record test names in parity and results on the Issue. Follow the [project checks](../agents/project-settings.md#checks). A cancelled runner, cross-build or simulation leaves the corresponding live check open. Recheck Kit before finishing. Items marked `ask` or `no` in the feature comparison stay outside these tickets unless the owner changes their scope.
