# Paradev (formerly Superset)

Research page on [ParadevAI/Paradev](https://github.com/ParadevAI/Paradev), checked on 25.12.2026 at commit `2b92613`, desktop 2.0.24. MIT now; earlier versions were under the Elastic License 2.0, so take code only from this commit or later. Electron, TypeScript. Not run.

macOS, an experimental Linux build, no Windows, phones ([README:202](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L202)). 17.7k stars, 820 Homebrew installs in 30 days. Local work is free; automations, cloud and phones need a paid plan ([README:397](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L397)).

## 1. Agents, processes, recovery

- Any CLI agent in a terminal; Claude Code, Codex, OpenCode and Pi also as a chat ([README:194](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L194)).
- Terminals belong to a daemon. **When the daemon is updated, it passes its open terminals to its successor**: the PTY handles go through inherited descriptors, and the bookkeeping and replay buffers through a snapshot file ([snapshot.ts:1](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/packages/pty-daemon/src/SessionStore/snapshot.ts#L1-L24), [handoff.ts:1](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/packages/pty-daemon/src/protocol/handoff.ts#L1-L21)). Shells survive an upgrade of the thing that holds them.
- After a restart of the machine sessions do not resume by themselves: [#3496](https://github.com/ParadevAI/Paradev/issues/3496), open.

## 2. Feed

Lists use `@tanstack/react-virtual` ([package.json:150](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/apps/desktop/package.json#L150)). No published figures.

## 3. Threads and worktrees

- A worktree per workspace. Archiving can be undone and touches nothing; the default retention of an archived workspace is 24 hours. Deleting marks the row first, does the slow work after, and a check at start-up finishes what a crash interrupted ([archive-state.ts:4](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/packages/host-service/src/workspaces/archive-state.ts#L4-L24)).
- The same prompt can go to several agents, each on its own branch, and the best diff is kept ([README:242](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L242)).
- Agents drive the app through a CLI, an SDK and MCP ([README:157](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L157-L161)).

## 4. Review, remote, mobile

- Diffs can be commented and **edited in place**; chosen lines go to an agent, also to another agent than the author ([README:87](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L87-L91), [:250](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L250)).
- Design mode: click an element of the page and describe the change ([README:103](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L103)).
- Phones start agents, follow them and merge ([README:145](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L145)).

## 5. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#8108](https://github.com/ParadevAI/Paradev/issues/8108) | With 209 workspaces on 7 hosts the window takes about 60% of a core, and typing stalls every 2–3 s: each event refreshes the sidebar | Body |
| [#4198](https://github.com/ParadevAI/Paradev/issues/4198) | Input lag from git processes over all open workspaces | Body |
| [#3496](https://github.com/ParadevAI/Paradev/issues/3496) | Sessions do not resume after a restart | Body |
| [#6822](https://github.com/ParadevAI/Paradev/issues/6822) | CPU load of drawing | Title |
| [#4894](https://github.com/ParadevAI/Paradev/issues/4894) | The required sign-in | Title |

## Take

1. The handover of live terminals to a new version of the daemon.
2. A budget for many workspaces: git status only for what is visible, and sidebar work that does not grow with their number.
3. Deleting a worktree in two steps, with a check at start-up.
4. Sending lines to an agent other than the author.

## Avoid

1. Refreshing the whole sidebar on each event.
2. Git polling in every open worktree.
3. A sign-in for local work.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Any CLI in a terminal, four as chats | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L194) |
| Terminals outlive updates | Handed over between daemon versions | [code](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/packages/pty-daemon/src/protocol/handoff.ts#L1-L21) |
| Race | One prompt, several agents, compare diffs | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L242) |
| Review | Comment, edit, send lines, merge | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L87-L91) |
| Browser with design mode | Click an element, describe the change | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L103) |
| Ports | Found per workspace | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L103) |
| Automations | By schedule or by event | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L117) |
| Cloud workspaces | One machine each, paid | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L129-L131) |
| Phones | Start, follow, review, merge | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L145) |
| CLI, SDK, MCP | The whole app is scriptable | [README](https://github.com/ParadevAI/Paradev/blob/2b92613631c2f0aef5029d1f773a291f82fd11fb/README.md?plain=1#L157-L161) |
