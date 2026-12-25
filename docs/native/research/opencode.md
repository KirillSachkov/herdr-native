# OpenCode desktop

Research page on [anomalyco/opencode](https://github.com/anomalyco/opencode), `packages/desktop`, checked on 25.12.2026 at commit `990ce89`. MIT: code may be used with the notice. The app was not run. Performance figures are the project's own.

The desktop of the most starred open agent (236k stars; 38,001 Homebrew installs in 30 days, see [landscape.md](landscape.md)). Until v2.5 it was Electron. **Since v2.6.0 of 17.12.2026 it is native Rust** on Rune, the team's own GPU UI framework ([CHANGELOG:436](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/CHANGELOG.md?plain=1#L436-L440)). macOS, Windows, Linux, and the same app in a browser over WebGPU. It is the closest published answer to the question this project asks, and it is eight days old.

Claims of that release: up to 100 times faster, from 40 MB of CPU memory and 90 MB of GPU memory in Windows Task Manager, installers up to 40% smaller ([CHANGELOG:440](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/CHANGELOG.md?plain=1#L440), vendor). The figure is the window; the agent server is a separate process.

## 1. How it talks to agents

- One agent, its own, behind an HTTP server that the CLI shares. The app finds it through a local `service.json` ([ARCHITECTURE:78](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/ARCHITECTURE.md?plain=1#L78)). No ACP client for other agents.
- So its feed knows its data exactly, while ours has to serve several agents. The drawing carries over, the model does not.

## 2. Processes and recovery

- The server outlives the window. Terminals live in a separate PTY daemon with one owner; the owner can hand the daemon over with a ticket, otherwise losing the owner stops it ([process-daemon:14](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/process-daemon/README.md?plain=1#L14-L29)).
- [#58111](https://github.com/anomalyco/opencode/issues/58111) (body read, open): after sleep the client takes a healthy server for a dead one, because its probe has a 2-second limit, and kills it with the work in progress. **A probe that times out after sleep is not proof of death.**

## 3. Feed and streaming

Techniques, all in the MIT crate `session-view`:

| Technique | What it does | Code |
| --- | --- | --- |
| Settled prefix | A streaming reply is cut at the last safe blank line. All before it is memoized, only the last block is parsed and laid out. Falls back to a full pass for link definitions, HTML, indented code and display math | [stream_prefix.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/timeline/stream_prefix.rs#L1-L11) |
| Stamps of settled rows | A finished row is recognised by a stamp and its builder is skipped | [stamp_cache.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/timeline/stamp_cache.rs#L1-L9) |
| Adaptive drip | Batches of 32 or 100 ms become a steady flow per frame; unclosed markup never flashes; drains in 90 ms at the end of a turn | [line_reveal.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/line_reveal.rs#L1-L5) |
| Three follow states | Following, detached, and **anchored**: a pressed disclosure stays where it was on the screen | [follow.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/follow.rs#L1-L15) |
| Place per session | The first row under the top edge and its offset | [recall.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/recall.rs#L1-L7) |
| Seeded heights | Prose rows get a height on remount before they are laid out | [row_height.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/timeline/row_height.rs#L1-L3) |
| Cold history | Older complete turns are packed into zstd chunks of about 64 KiB, encoded off the UI thread; the hot tail stays raw | [cold_chunks.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/opencode-kit/src/model/cold_chunks.rs#L1-L14) |
| Rows inside a row | A big open group has its own virtual rows | [view.rs:42](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/turns/view.rs#L42-L46) |

Published measurements (CPU time of a frame on their machine, not time to the screen):

| Case | Before | After | Source |
| --- | --- | --- | --- |
| Warm switch between three tabs of 480 messages | 41.5–43.3 ms | 3.61–4.28 ms | [tab-switch:33](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/perf/tab-switch.md?plain=1#L33) |
| First visit to such a tab | 46.6–51.5 ms | 18.6–23.5 ms | [tab-switch:35](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/perf/tab-switch.md?plain=1#L35) |
| Switch with 300 worktrees | 80.86 ms | 6.14 ms | [worktrees:52](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/perf/tab-switch-worktrees.md?plain=1#L52) |
| Switch with 1,349 worktrees | 344.52 ms | 7.19 ms | [worktrees:57](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/perf/tab-switch-worktrees.md?plain=1#L57) |

## 4. Rules of the team worth reading

`packages/desktop/AGENTS.md` is a performance contract:

- Private memory at most 200 MB active, about 100 MB idle, on all three systems ([AGENTS:80](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L80)).
- Switching a tab is never debounced; only background requests are coalesced ([AGENTS:91](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L91)).
- Decorative loops run at 30 fps at most ([AGENTS:94](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L94)).
- Every cache has a byte limit ([AGENTS:88](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L88)). Sizes of hot structures are locked at compile time ([AGENTS:87](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L87)).
- No lasting backdrop blur on macOS: it pins 42–135 MiB ([AGENTS:85](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L85)).
- A performance comparison with the previous tag before each release ([AGENTS:100](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L100)).
- Heavy data is dropped off the UI thread ([memory:113](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/docs/memory-and-performance.md?plain=1#L113)). Background tabs reconnect staggered ([memory:76](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/docs/memory-and-performance.md?plain=1#L76)).
- The load profile `big` is 40 projects, 4,800 sessions and an open session of 10,000 messages ([perf:36](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/perf/README.md?plain=1#L36)).

## 5. Threads, worktrees, review

- Worktrees are created by the server through a replaceable strategy ([strategies.ts:13](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/core/src/worktree/strategies.ts#L13-L22)).
- At the end of a run the feed shows a card of changed files with line counts, each opening to its diff; five files, then “Show all” ([turn_diff.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/turn_diff.rs#L1-L6)). Code and split diffs are virtual ([README:58](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L58)).

## 6. Remote and mobile

The app keeps a list of servers ([opencode-servers](https://github.com/anomalyco/opencode/tree/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/opencode-servers)), and the same code runs in a browser ([README:15](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L15)). I found no native phone app in the repository paths I read.

## 7. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#72109](https://github.com/anomalyco/opencode/issues/72109) | “Allow once” went into a menu, “Always allow” became the main button; the reporter went back to 2.5.1 | Body |
| [#71707](https://github.com/anomalyco/opencode/issues/71707) | The page with all sessions disappeared in the rewrite (closed) | Body |
| [#72203](https://github.com/anomalyco/opencode/issues/72203) | The projects page was removed | Title |
| [#61653](https://github.com/anomalyco/opencode/issues/61653) | 2.7 GB and 1.5 cores with a long idle session, Windows, the Electron version | Body |
| [#55699](https://github.com/anomalyco/opencode/issues/55699) | Scroll place lost on switching (closed) | Title |
| [#56285](https://github.com/anomalyco/opencode/issues/56285) | A fast scroll up snaps back down (closed) | Title |

The complaints about the native version are about what it lost, not about speed. It is a warning for a rewrite: parity first.

## Take

1. The settled prefix: it closes the one hole in Zed's feed. Its fallbacks are the specification.
2. The third follow state for disclosures.
3. Cold turns packed off the UI thread.
4. A published load profile, a memory budget in real private memory, and a check against the previous release.
5. 30 fps for ornaments, no lasting blur.
6. A headless mode that renders any scene to a picture and dumps the element tree ([README:60](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L60)).

## Avoid

1. “No automated tests” as a policy ([AGENTS:22](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/AGENTS.md?plain=1#L22)).
2. Losing screens people use in a rewrite.
3. Making a permanent permission the easy button.
4. Judging a server dead by one short time limit.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Its own, any model provider | [README](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md) |
| Shared server | The CLI and the app see the same sessions | [ARCHITECTURE](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/ARCHITECTURE.md?plain=1#L78) |
| Terminals | Ghostty's engine, tabs that outlive the window | [process-daemon](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/process-daemon/README.md) |
| Browser pane | Chromium downloaded on first use | [README:57](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L57) |
| Changed files of a run | A card in the feed with diffs | [turn_diff.rs](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/turn_diff.rs#L1-L6) |
| Visual replies | Native widgets and diagrams from a `ui` block | [README:58](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L58) |
| Office previews | Downloaded on demand | [README:58](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L58) |
| Dictation | Local | [README:58](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L58) |
| Plugins | JavaScript, reloaded live | [README:59](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L59) |
| Jump to latest | Appears more than one screen from the end | [follow.rs:12](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/crates/session-view/src/follow.rs#L12-L13) |
| Web version | The same app over WebGPU | [README:15](https://github.com/anomalyco/opencode/blob/990ce89a6a615c017e76714a9612e4e5ae9bcf53/packages/desktop/README.md?plain=1#L15) |
