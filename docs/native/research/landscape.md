# Desktop apps for many coding agents: the field on 25.12.2026

Orca, T3 Code, bb and Herdr are studied on their own pages and appear here only for scale. No app was installed or run; what a vendor says about itself is marked “vendor”. This field changes by the month: check the date before relying on a row.

## What changed this autumn

Names from half a year ago mislead:

- Cursor is **Grok Build** since 30.11.2026 ([announcement](https://grok.com/news/cursor-is-now-grok-build)).
- Superset is **Paradev**, now under MIT ([repository](https://github.com/ParadevAI/Paradev)).
- The **Codex** app is a part of the ChatGPT desktop app ([documentation](https://learn.chatgpt.com/docs/code-review)).
- **Conductor** goes to Meta; its shutdown was announced and taken back in November ([account](https://enjoy.dev/blog/conductor-joining-meta/)).
- **OpenCode** left Electron for native Rust on 17.12.2026 ([CHANGELOG](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/CHANGELOG.md?plain=1#L436-L440)).
- Zed's makers opened a second app, **Delta**, for conversations with agents ([announcement](https://zed.dev/blog/introducing-delta)).
- Crystal is deprecated in favour of Nimbalyst ([repository](https://github.com/stravu/crystal)).

## The chosen ten

| App | What it is | Stack | Code, licence | Agents and protocols | Platforms | Price | Version seen |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [Zed](zed.md) | Editor with an agent panel and threads | Rust, GPUI | Open: GPL-3.0-or-later, `gpui` Apache-2.0 | Own; others over ACP; terminals | macOS, Windows, Linux | $0, Pro $10 | v1.33.0, 16.12 |
| [OpenCode desktop](opencode.md) | Client of one open agent | Rust, Rune | Open: MIT | Own server over HTTP | macOS, Windows, Linux, web | App free | v2.6.7, 22.12 |
| [Ghostex](ghostex.md) | Chats, terminals, coordinators | Rust, GPUI | Open: MIT | Native drivers, ACP, terminals | macOS, Windows, Linux, phones | Free | 14.2.0, 25.12 |
| [Codex in ChatGPT](codex-app.md) | OpenAI's own client | Not published | Closed; CLI Apache-2.0 | Codex app-server | macOS, Windows, phones | Not checked | 26.1209, 10.12 |
| [Claude Code desktop](claude-code-desktop.md) | Anthropic's own client | Electron | Closed | Claude Code | macOS, Windows, Linux beta | Not checked | Docs of 25.12 |
| [Grok Build](grok-build.md) | Formerly Cursor | Electron | Closed | Own agent, several models | macOS seen | Not checked | 3.35.11, 20.12 |
| [Conductor](conductor.md) | Worktrees with agents | Not published | Closed | Six agents | macOS, iOS | Free, $50, $60 (competitor's page) | 0.107.1, 21.12 |
| [Paradev](paradev.md) | Worktrees with agents | Electron | Open: MIT | Any CLI; four as chats | macOS, Linux experimental, phones | Local free, paid plans | 2.0.24, 24.12 |
| [Paseo](paseo.md) | Daemon with many clients | Node, Electron, Expo | Open: Apache-2.0 | Eight agents: SDK, app-server, ACP | Desktop, phones, web | Free | v0.22.5 nightly |
| [Warp](warp.md) | Terminal with agents | Rust, own GPU framework | Open: AGPL-3.0, UI crates MIT | Own; 18 others in a terminal | macOS, Windows, Linux | $0, $20, $200 | Commit of 24–25.12 |

**Copying code:** allowed with the notice from GPUI, OpenCode, Ghostex, Paradev, Paseo and Warp's `warpui` crates. Zed's other crates, the rest of Warp, cmux, Kandev and Zuse are ideas only.

## Evidence of use

| App | GitHub stars | Homebrew installs, 30 days | Agent users naming it, 2026 |
| --- | --- | --- | --- |
| Codex | 140k (CLI) | 107,343 (`chatgpt`, all uses) | 29.5% |
| Claude | – | 99,994 (`claude`, all uses) | 65.5% (Claude Code) |
| OpenCode desktop | 236k (project) | 38,001 | 13.6% |
| Grok Build | – | 37,877 (`grok-build-app`) | 25.5% (Cursor) |
| Zed | 97.6k | 35,965 | Not listed |
| Warp | 66.4k | 22,121 | 5.2% |
| Paseo | 28.9k | 7,424 | Not listed |
| Conductor | – | 2,131 | Not listed |
| Paradev | 17.7k | 820 | Not listed |
| Ghostex | 1.9k | 419 | Not listed |
| For scale: T3 Code | 112k | 17,450 | Not listed |
| For scale: Herdr app | 4.4k | 5,662 | Not listed |

Sources, all of 25.12.2026: the GitHub API; [Homebrew's 30-day counts](https://formulae.brew.sh/api/analytics/cask-install/homebrew-cask/30d.json); [Stack Overflow survey of 2026](https://survey.stackoverflow.co/2026/ai/data), 12,255 users of agents. Homebrew counts Macs that installed by `brew` and still send statistics: good for order, not for size. Survey numbers are about the agent, not its desktop app.

## How the choice was made

1. A list of candidates from the task and four current overviews: [ai.dosa.dev](https://ai.dosa.dev/blog/conductor-alternatives) (06.11), [enjoy.dev](https://enjoy.dev/blog/t3-code-alternatives/) (14.12, by a competitor), [rywalker.com](https://rywalker.com/research/mac-coding-agent-apps) (16.09, 44 apps), [bossanova.dev](https://bossanova.dev/conductor-alternatives/) (09.10, by a competitor).
2. Use: installs, stars, the survey.
3. Fit with this project. **Ghostex is here for its stack, not for its size**: it is the only other finished GPUI app found with chats of Claude and Codex over a daemon. Paseo is here for its written engineering.

Left out:

| App | Why |
| --- | --- |
| cmux | A Swift terminal, 29.3k stars but 4,023 installs; its main idea, a mark on the pane that needs you, is in Warp too |
| Vibe Kanban, Happy | 29.1k and 25.2k stars. A board, and a phone client; neither is a desktop chat first |
| Emdash, Nimbalyst, Sculptor | 688, 384 and 6 installs; Paradev covers the same ground |
| Amp, Factory | 673 and 604 installs of their apps |
| GitHub Copilot app, Goose, JetBrains Air | 3,834, 3,893 and 84 installs. Copilot itself is used by 58.7% in the survey, mostly inside editors by my reading, so **its young app deserves a look in the next pass** |
| Antigravity | 44,882 installs, 16% in the survey: an editor of Google around one agent. Left out for time, not for weakness |
| super.engineering | A native Rust and Metal app, closed alpha: nothing to read yet but [a competitor's comparison](https://paradev.com/compare/superset-vs-super-engineering) |
| pi-gpui, Okena, Zuse, Arbor | Small GPUI or Rust projects of 83–842 stars; Arbor is archived |

## What these apps converge on

1. **Native drawing.** OpenCode moved, Ghostex and Delta began there. “Native” alone is no longer a difference. Smoothness that is measured in public still is.
2. **The agent outlives the window.** Ghostex, Paseo, Paradev, OpenCode, and Conductor since 0.103. In Zed an agent ends with the app.
3. **The next step: agents outlive the daemon.** Ghostex runs a host process per chat; Paradev passes live terminals to the new version of its daemon.
4. **One place for what needs the person.** Ghostex's Inbox, the decisions of Conductor's conductors, Warp's notification centre.
5. **A thread that runs threads.** Conductor, Ghostex, Paseo, Claude Code desktop, Paradev by CLI and MCP.
6. **A worktree per thread that can be thrown away.** Snapshot, delete, restore: Codex and Zed do it in full.
7. **A comment on a diff line is a message to the agent.** Codex, Claude Code desktop, Conductor, Paradev and Warp have it; in Zed it is the loudest wish ([#59157](https://github.com/zed-industries/zed/issues/59157)).
8. **Resuming by itself**: after a restart, after a limit, all at once.
9. **The phone steers the computer.** Pairing by QR code is the norm.
10. **Several protocols at once.** Claude by its SDK, Codex by the app-server, the rest by ACP. None of the open apps that serve several agents gets by with one protocol.

## Where all of them are weak

- **The longest chat.** Grok Build's staff confirm freezes with very long chats ([forum, 21.12.2026](https://forum.cursor.com/t/more-memory-used-more-freezing/181104)); Zed chokes on replay ([#66457](https://github.com/zed-industries/zed/issues/66457)); Conductor and Claude have a history of memory growth.
- **Many threads.** The cost of a sidebar that refreshes on each event ([#8108](https://github.com/ParadevAI/Paradev/issues/8108)) and of an idle server ([#727](https://github.com/maddada/Ghostex/issues/727)).
- **Processes left behind.** Paseo ([#1937](https://github.com/getpaseo/paseo/issues/1937)), Ghostex ([#1747](https://github.com/maddada/Ghostex/issues/1747)), Zed on Windows ([#46474](https://github.com/zed-industries/zed/issues/46474)).
- **Numbers.** Of the ten, I found measurements with a described method only at OpenCode and Paseo.

## What our app should take

In order of worth, with the page where it is explained:

1. The GPUI list with narrow events and a logical anchor ([zed.md](zed.md), sections 1–2), plus the settled prefix, so that one long reply is not parsed again on each step ([opencode.md](opencode.md), section 3).
2. A cached transcript view and one 30 fps clock for ornaments ([ghostex.md](ghostex.md), section 2).
3. An agent host per chat, outside both the app and the server ([ghostex.md](ghostex.md), section 1).
4. History by epoch and sequence, paged by whole turns, with old turns packed off the UI thread ([paseo.md](paseo.md), [opencode.md](opencode.md)).
5. Budgets as a gate: memory, a tab switch, the gap between updates in a stream, and idle load with 200 threads. The `big` profile of OpenCode is a ready scenario.
6. An inbox with answers in place, with “blocked” always naming its cause ([ghostex.md](ghostex.md), [warp.md](warp.md)).
7. Diff comments sent as one batch, and “last turn” as a scope ([claude-code-desktop.md](claude-code-desktop.md), [codex-app.md](codex-app.md)).
8. Worktrees with snapshot and restore, deleted in two steps ([zed.md](zed.md), [paradev.md](paradev.md)).
9. Idle processes collected by written rules, and a check that nothing is left ([paseo.md](paseo.md)).

## Not verified

- No app was run. Every figure of speed and memory is its maker's or one user's.
- How the closed apps work inside; the stacks of Conductor and of the ChatGPT app.
- Prices of ChatGPT, Claude and Grok.
- Some facts about the Codex app come from search summaries; the page marks them.
- Issues marked “Title” were seen in a list, not read.
- Talk on Reddit and in Discord.
