# Zed

Research page on [zed-industries/zed](https://github.com/zed-industries/zed), checked on 25.12.2026. Code was read at commit `51241d4` of Zed and `9b5c8f9` of [zed-industries/gpui](https://github.com/zed-industries/gpui). The app was not installed or run. Speed figures are the vendor's unless a line says otherwise.

An editor in Rust on GPUI with an agent panel and a sidebar of threads. Latest release v1.33.0 (16.12.2026), 97.6k stars. macOS, Windows, Linux. Personal plan $0 with own keys or external agents, Pro $10, Business $30 a seat ([pricing](https://zed.dev/pricing)).

**Licence, read this first.** Everything under `crates/agent*`, `acp_thread`, `markdown`, `sidebar`, `action_log` is GPL-3.0-or-later: ideas only, no copying, no close rewriting. The `gpui` crate is Apache-2.0: its code may be used with the notice. Each section below says which side it is on.

## 1. The list: how thousands of rows of different height scroll (gpui, Apache-2.0)

Our vendored GPUI already has every call named here.

- Rows live in a balanced tree, not an array: `SumTree<ListItem>` ([list.rs:61](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L61-L78)). A row is `Unmeasured` with a size hint, or `Measured` ([list.rs:232](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L232-L240)). The tree sums counts and heights ([list.rs:293](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L293-L303)), so finding the row at a pixel, or the pixel of a row, costs O(log n).
- **The scroll position is a row and an offset inside it**, never a pixel from the top ([list.rs:81](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L81-L88)). Rows above can grow, load or shrink and the reader does not move.
- **Only the visible rows and an overdraw band are built.** `layout_items` goes from the anchor down, fills upward if the bottom was reached, then measures the band ([list.rs:1080](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L1080-L1090)).
- **Following the tail is a mode of the list** ([list.rs:102](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L102-L108)). Scrolling up stops it, arriving at the bottom starts it. `pause_following_tail` stops it from code ([list.rs:635](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L635-L645)).
- **A change of one row is announced**, by `remeasure_items(range)` ([list.rs:417](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L417-L419)) or `splice`. The old height stays as the hint. An off-screen row that changes height without this call makes the scrollbar and the position wrong.
- `remeasure()` for a font or width change keeps the place in proportion inside the top row ([list.rs:405](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L405-L408)).
- `set_item_measurement_readiness`: a row whose markdown is still being parsed has a provisional height, which the list measures again ([list.rs:648](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L648-L650)).
- `splice_focusable`: a focused row stays alive off-screen, so an edit in an old message keeps its cursor ([list.rs:505](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L505-L512)).
- `with_uniform_item_height` gives unmeasured rows a height, so the scrollbar is usable before measuring ([list.rs:355](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L355-L365)). `scrollbar_drag_started` freezes the total height while the thumb is held ([list.rs:771](https://github.com/zed-industries/gpui/blob/9b5c8f975d1888f4d4c343af726f7a463d027bba/crates/gpui/src/elements/list.rs#L771-L775)).

## 2. The conversation view (GPL, ideas only)

- One `ListState`, top-aligned, 2,048 px of overdraw, tail mode, readiness tied to “this entry has a pending markdown render” ([conversation_view.rs:1757](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view.rs#L1757-L1770)).
- Opening a thread puts all entries in at once, then restores the saved position (row and offset) or goes to the end ([conversation_view.rs:1772](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view.rs#L1772-L1790)). The position is saved with the thread, on a throttle, from a deferred scroll handler ([thread_view.rs:1427](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view/thread_view.rs#L1427-L1460)).
- The model emits narrow events: a new entry is one insertion, an updated entry is one `remeasure_items(i..i+1)`, a removal is one splice ([conversation_view.rs:2153](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view.rs#L2153-L2207)). Nothing rebuilds the list during a stream.
- Expanding a long block while following pauses the following first, since the reader wants its beginning ([thread_view.rs:5511](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view/thread_view.rs#L5511-L5527)).
- The “generating” indicator is one extra row of the list ([thread_view.rs:9045](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/conversation_view/thread_view.rs#L9045-L9062)), so it follows the same scroll rules as text.

## 3. Streaming markdown (GPL, ideas only)

Three stages, each with its own rate:

1. **Pacing.** Arriving text goes into a buffer. A 16 ms timer reveals bytes in proportion to the backlog, so that all of it shows within 200 ms ([acp_thread.rs:4041](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/acp_thread/src/acp_thread.rs#L4041-L4047)). The buffer is a cursor over the source, not a second copy ([acp_thread.rs:3985](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/acp_thread/src/acp_thread.rs#L3985-L3990)). A change of target, a tool call or a stop flushes it at once ([acp_thread.rs:6184](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/acp_thread/src/acp_thread.rs#L6184-L6235)).
2. **Parsing.** One background parse at a time. Text that arrives meanwhile sets a flag, and one more parse runs after ([markdown.rs:1262](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/markdown/src/markdown.rs#L1262-L1289)). Code highlighting is computed in the same task. The result is an immutable `Arc` ([markdown.rs:1558](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/markdown/src/markdown.rs#L1558-L1575)), so the UI thread only swaps a pointer.
3. **Layout.** `request_layout` walks all events of the message ([markdown.rs:2792](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/markdown/src/markdown.rs#L2792-L2800)).

**The weak place:** each parse covers the whole message and each layout walks the whole message. The list is virtual, a message is not. One very long reply costs more the longer it gets. OpenCode solves this part, see [opencode.md](opencode.md).

## 4. Threads on disk and in memory (GPL, ideas only)

| Store | What | Note |
| --- | --- | --- |
| `threads` | Zed's own agent: the whole thread as JSON, zstd, one SQLite blob ([db.rs:528](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent/src/db.rs#L528-L608)) | Rewritten in full on each save |
| `sidebar_threads` | Title, agent, dates, folders, archived, remote: small rows for the sidebar ([thread_metadata_store.rs:1584](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/thread_metadata_store.rs#L1584-L1600)) | The sidebar never opens a thread to draw it |
| External agents | History stays with the agent and is replayed through ACP on opening | The source of the complaints about replay below |

- Saving: one pending save per session, the newest wins ([agent.rs:1970](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent/src/agent.rs#L1970-L2040)). Stream chunks do not cause saves ([agent.rs:400](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent/src/agent.rs#L400-L410)).
- Memory: idle threads above the setting `max_idle_retained_threads` are unloaded, oldest first ([agent_panel.rs:4366](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/agent_panel.rs#L4366-L4395)). Threads that run, or hold typed text, stay.

## 5. ACP agents (GPL, ideas only)

- Tries ACP v2 behind a feature flag and falls back to v1 on a fresh connection ([acp.rs:137](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp.rs#L137-L181)).
- Requests that a session sends before it has finished resuming are held until it has ([acp.rs:279](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp.rs#L279-L310)). Without this a permission request races the transcript.
- On exit it drains output for 250 ms and shows the tail of stderr in the error ([acp.rs:94](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp.rs#L94-L115)).
- Load and fork are asked as capabilities ([v1.rs:1570](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp/v1.rs#L1570-L1575), [v1.rs:1670](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp/v1.rs#L1670-L1680)).
- **The agent is a child of the app and is killed with it** ([transport.rs:18](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp/transport.rs#L18-L24)). Quitting Zed ends the turn. For us this is the main thing to do otherwise.
- Agents come from the ACP Registry ([external-agents.md:16](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md?plain=1#L16-L26)).

## 6. Threads and worktrees

- Sidebar grouped by project, each header with counts of running and waiting threads; the list is a second GPUI list ([sidebar.rs:389](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/sidebar/src/sidebar.rs#L389-L400)). Zed says it was tested with “hundreds of threads” ([blog, 22.04.2026](https://zed.dev/blog/parallel-agents), vendor).
- A switcher cycles through recent threads ([parallel-agents.md:32](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L32)). History searches titles only ([:44](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L44)). Threads made in other clients of the same agent can be imported ([:46](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L46-L50)).
- Terminal threads sit beside agent threads ([terminal-threads.md](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/terminal-threads.md)).
- A worktree is chosen per thread. A `create_worktree` task hook prepares it ([parallel-agents.md:82](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L82-L92)).
- **Archiving a thread puts its worktree away without losing work**: staged and unstaged states become two commits held by a git ref, the folder is deleted, and opening the thread restores it ([thread_worktree_archive.rs:486](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_ui/src/thread_worktree_archive.rs#L486-L500), [parallel-agents.md:40](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L40)).

## 7. Review of changes

- An action log records which edits of a buffer are the agent's, apart from the person's own ([action_log.rs:50](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/action_log/src/action_log.rs#L50-L65)). Review is keep or reject by hunk, file or all, and a reject can be undone ([action_log.rs:978](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/action_log/src/action_log.rs#L978-L985)).
- One pane holds all changed files, editable ([agent-panel.md:123](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L123-L132)).
- Comments on diff lines that go to the thread are missing, and are the most wanted item I found: [#59157](https://github.com/zed-industries/zed/issues/59157), 198 reactions, open.
- “Follow” moves the editor to what the agent reads or edits ([agent-panel.md:94](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L94-L99)).

## 8. Remote and mobile

In a remote project the agent's command runs on the remote host ([transport.rs:52](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp/transport.rs#L52-L80)), and external agents may take credentials there ([external-agents.md:161](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md?plain=1#L161-L163)). I found no phone app; Delta threads open in a browser ([blog](https://zed.dev/blog/introducing-delta)).

## 9. Delta, Zed's second app

A closed app of the same team, for conversations with agents and not for files. Announced 12.08.2026. Zed's reasoning: “the thread is where software happens now” ([introducing Delta](https://zed.dev/blog/introducing-delta)).

- A thread replicates its conversation and its worktree together, live, through DeltaDB; the repository stays an ordinary git one for others (same page, vendor).
- Comments attach to live code, not to a snapshot, so they stay right as code changes (same page, vendor).
- Reverting rewinds conversation and files together. Agent Blame shows which conversation wrote a line. Free and $10 plans; thread content is kept on Zed's servers ([review by T. Rochette, 22.12.2026](https://tomrochette.com/agents/surfaces/delta/)).
- “120 fps” is a vendor claim ([delta.dev](https://delta.dev/)).

## 10. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#66457](https://github.com/zed-industries/zed/issues/66457) | A 22 MB transcript (1,038 messages, 36 screenshots) replayed over SSH: UI thread at 100%, memory 380 MiB to 1.3 GiB in 90 s | Body |
| [#61702](https://github.com/zed-industries/zed/issues/61702) | Remote replay opens a buffer for every path mentioned: 428 MiB to 3.2 GiB | Body |
| [#43772](https://github.com/zed-industries/zed/issues/43772) | Large content is slow, asks for lazy loading | Body |
| [#62283](https://github.com/zed-industries/zed/issues/62283) | Every prompt hangs in a repository with many untracked files: the checkpoint has no time limit (closed) | Body |
| [#43338](https://github.com/zed-industries/zed/issues/43338) | Slow start and lag with Claude Code (November 2025, closed) | Body |
| [#46474](https://github.com/zed-industries/zed/issues/46474) | Orphan Node processes on Windows | Body |
| [#58676](https://github.com/zed-industries/zed/issues/58676) | Search across the text of threads | Title |
| [#21146](https://github.com/zed-industries/zed/issues/21146) | Battery use | Title |

The first two say the same thing: the drawing is fast, and **replaying a whole history through the UI thread is what breaks it**.

## Take

1. The list as it is: logical anchor, tail mode, `remeasure_items` for one row, readiness for rows being parsed, a frozen height during a scrollbar drag.
2. Narrow model events (inserted, updated i, removed range) that map one to one to list calls.
3. Three rates for a stream: arrival, a 16 ms reveal that drains the backlog in about 200 ms, one background parse at a time.
4. Scroll place saved per thread as row and offset.
5. A small table for the sidebar, apart from the transcripts.
6. Unloading idle threads by a limit, never those with a draft or a running turn.
7. Archiving a worktree into commits under a ref, with restore.
8. Holding a session's requests until its resume is finished.

## Avoid

1. Agents as children of the window.
2. Replaying a long history on the UI thread, or touching files while replaying.
3. Parsing and laying out a whole message on each step.
4. Writing the whole thread as one blob on each save.
5. A checkpoint that can block a prompt without a time limit.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Own agent, external ones over ACP, any CLI as a terminal thread | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md) |
| Agent registry | Install and update from the app | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md?plain=1#L16) |
| Sidebar of threads | By project, with status and agent | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L16) |
| Thread switcher | Cycles recent threads from the keyboard | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L32) |
| Archive and history | Archived threads are kept, found by title, restored on click | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L36-L44) |
| Import | Takes sessions from external agents, safe to repeat | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md?plain=1#L194-L202) |
| Worktree per thread | Chosen by the person, with a setup hook | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/parallel-agents.md?plain=1#L82-L92) |
| Several folders | One thread may work in several repositories | [blog](https://zed.dev/blog/parallel-agents) |
| Queue | Messages sent during a turn wait, can be edited, removed or sent now | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L63-L70) |
| Follow the agent | The editor moves with it | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L94-L99) |
| Keep awake | Holds off sleep while agents work | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L101-L107) |
| Review | Keep or reject by hunk, file, all; undo of a reject | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/agent-panel.md?plain=1#L123-L132) |
| Protocol log | A view of ACP messages for bug reports | [docs](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/docs/src/ai/external-agents.md?plain=1#L206-L214) |
| Comments on a diff to the agent | Missing, asked for | [#59157](https://github.com/zed-industries/zed/issues/59157) |
| Survives quitting | No | [code](https://github.com/zed-industries/zed/blob/51241d4560e98778bbf56a645655652b45993e96/crates/agent_servers/src/acp/transport.rs#L18-L24) |
