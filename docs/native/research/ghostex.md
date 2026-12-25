# Ghostex

Research page on [maddada/Ghostex](https://github.com/maddada/Ghostex), checked on 25.12.2026 at commit `ee83abc`, version 14.2.0 of the same day. MIT: code may be used with the notice. Not run. No published speed or memory figures were found.

**The closest rival by stack**: a GPUI app in Rust that shows chats of Claude, Codex and others, with a daemon under it. Small by use (1.9k stars, 419 Homebrew installs in 30 days), but its code answers many questions we are about to meet. macOS, Windows, Linux, iOS, Android; free.

## 1. Agents, processes, recovery

- The server `gxserver` owns sessions; each session runs inside `zmx`, a session keeper.
- For chats, a small host process, `ghostex acp-host`, runs **inside** `zmx` and holds the agent. A reload of the server or a rebuild of the app leaves the turn and its pending approvals alive ([acp/mod.rs:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/acp/mod.rs#L1-L12), [channel.rs:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/acp/channel.rs#L1-L6)).
- It has native drivers for Claude, Codex, Grok, Muse, OpenCode and Pi beside general ACP ([server/src/acp](https://github.com/maddada/Ghostex/tree/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/acp)).
- The rules for restoring a closed session live in the server, so desktop, CLI and phone behave the same; agent, account, model and launch flags come back too ([previous_session_restore.rs:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/previous_session_restore.rs#L1-L30)).
- **Memory guard**: when the system runs critically short of memory, the server acts on the session that uses the most, first on its heaviest command, then on the agent, and says so in a card in the chat ([memory_guard:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/memory_guard/mod.rs#L1-L20)).

## 2. Feed and streaming

| Technique | Detail | Code |
| --- | --- | --- |
| GPUI list | Top alignment, 400 px overdraw, tail mode | [state.rs:854](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/state.rs#L854-L855) |
| Cached transcript | The transcript is a `.cached()` view, redrawn only if the chat changed, not on frames of an indicator | [transcript_host.rs:107](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/transcript_host.rs#L107-L126) |
| One clock for indicators | All spinners share a 30 fps timer; at 120 Hz each used to redraw the whole window | [indicator_animation.rs:13](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/helpers/indicator_animation.rs#L13-L26) |
| Bounded parsed text | At most 320 parsed views per chat; up to 4 KB is parsed at once so the first height is exact | [rich_markdown.rs:54](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/rich_markdown.rs#L54-L59) |
| One row remeasured | A finished parse remeasures its own row only | [rich_markdown.rs:1273](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/rich_markdown.rs#L1273-L1296) |
| Paged history | 300 rows first, 200 more near the top, and above 1,000 they are let go when the reader is back at the end | [constants.rs:6](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/packages/gx-chat-core/src/session/constants.rs#L6-L13) |
| A long answer stops at its top | The final reply is held at its beginning, in place of following to its end | [reply_arrival.rs](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/reply_arrival.rs#L1-L6) |
| Disclosure anchor | An opened block keeps its header under the pointer | [disclosure_anchor.rs](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/disclosure_anchor.rs#L1-L8) |
| No skeleton | A short blank hold, then a fade | [transcript_reveal.rs](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/apps/desktop/src/app/native_chat/transcript_reveal.rs#L1-L10) |

## 3. Threads, coordinators, inbox

- **Coordinator threads** start and follow other threads, each in its own worktree, on any agent and any of the computers ([README:39](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L39-L41)).
- **One Inbox for every project and computer** lists what waits for the person and what is finished, urgent first; answers are given in place with five seconds to undo ([CHANGELOG:60](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L60)). “Catch up” shows the same items one card at a time ([:61](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L61)).
- Workers close by themselves two hours after finishing, after their open questions went to the Inbox. Unmerged work keeps a chat open ([:64](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L64)).
- One chat can change its agent, project or computer and stays the same row with the same history ([:71](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L71-L72)).
- A sent message waits five seconds and can be taken back ([:73](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L73)). A message that failed to send is kept.
- A worktree is an attribute of a session, not a project of its own ([worktree_sessions.rs:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/worktree_sessions.rs#L1-L18)).

## 4. Changes, remote, mobile

- Commit, push, sync and pull request run in the server that owns the repository, so the rules are the same for a remote one ([git_ship_workflow.rs:1](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/git_ship_workflow.rs#L1-L14)). Files and diffs use components of Pierre, a web library ([README:192](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L192)).
- Other computers join over its own connection or SSH; phone apps read, answer and preview ([README:65](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L65), [:97](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L97)).

## 5. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#727](https://github.com/maddada/Ghostex/issues/727) | The server used 20–50% of a core with about 11 sessions and nothing changing (closed) | Body |
| [#1747](https://github.com/maddada/Ghostex/issues/1747) | Five sleeping chats kept their processes, 2.1 GB together (closed) | Body |
| [#2347](https://github.com/maddada/Ghostex/issues/2347) | The first message to new Claude sessions fails; messages stick in the box (open) | Body |
| [#1600](https://github.com/maddada/Ghostex/issues/1600) | 36% CPU idle with about 80 sessions, Linux (closed) | Title |
| [#1633](https://github.com/maddada/Ghostex/issues/1633) | UI-thread load and growing memory (closed) | Title |
| [#1997](https://github.com/maddada/Ghostex/issues/1997) | A draft was cleared (open) | Title |

Native code did not save it from load at idle or from processes nobody stopped.

## Take

1. The agent host as a process of its own, which outlives both the window and the server.
2. The transcript as a cached view, plus one 30 fps clock for all ornaments.
3. Letting paged history go when the reader returns to the end.
4. Holding a long final answer at its beginning. Offer it as a setting: following is what most apps do.
5. The Inbox with answers in place and undo; unsend.
6. The memory guard, with a visible card.
7. “Asleep” must mean that no process is left. Test it by counting processes.

## Avoid

1. The breadth: dozens of features in one release, while sending a message still fails for some.
2. Driving Claude by typing into its terminal: the error name in [#2347](https://github.com/maddada/Ghostex/issues/2347) (“composer not cleared”) suggests that the failed first messages come from there.
3. A server that works while nothing changes.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Native drivers, ACP, and CLIs in terminals | [code](https://github.com/maddada/Ghostex/tree/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/acp) |
| Survives app and server reload | The host process keeps the turn and the approvals | [code](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/acp/channel.rs#L1-L6) |
| Coordinator | One thread runs the others and reports | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L21-L23) |
| Inbox | All projects and computers, answer in place, undo | [CHANGELOG](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L60) |
| Catch up | Waiting items as cards, keys 1–4 answer | [CHANGELOG](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L61-L62) |
| Change agent in a chat | Same row and history, a line marks the change | [CHANGELOG](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L71) |
| Move a chat | To another project or computer, code stays | [CHANGELOG](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L72) |
| Unsend | Five seconds, adjustable | [CHANGELOG](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/CHANGELOG.md?plain=1#L73) |
| Restore a closed session | Agent, account, model and flags included | [code](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/previous_session_restore.rs#L1-L30) |
| Memory guard | Stops the heaviest command, then the agent | [code](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/server/src/memory_guard/mod.rs#L1-L20) |
| Pages | An agent answers with an interactive page | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L203-L211) |
| Usage and accounts | Claude and Codex limits, account switching | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L97) |
| Automations | Scheduled prompts | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L97) |
| Phones | Pair with one scan, push when finished | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L65) |
| Editor | VS Code on demand | [README](https://github.com/maddada/Ghostex/blob/ee83abccc649d64cb2cea925841585b2db65f0e4/README.md?plain=1#L97) |
