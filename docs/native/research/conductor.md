# Conductor

Checked on 25.12.2026 from [its documentation](https://www.conductor.build/docs) and [changelog](https://www.conductor.build/changelog). Closed app for macOS with an iOS client. Latest release seen 0.107.1 (21.12.2026). Not installed, not run. 2,131 Homebrew installs in 30 days.

The app that made “a worktree for each agent” ordinary. In November 2026 its makers announced a move to Meta and a shutdown, and took the shutdown back a week later ([account by enjoy.dev](https://enjoy.dev/blog/conductor-joining-meta/), a competitor). Free plan, Pro $50, Teams $60 according to [another competitor](https://bossanova.dev/conductor-alternatives/).

## What is published

- **Agents.** Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity ([docs](https://www.conductor.build/docs)). The protocols are not named.
- **Processes and recovery.** Updating or restarting the app does not stop local agents since 0.103.0, and updates unpack while they download ([0.103.0](https://www.conductor.build/changelog/0.103.0-antigravity-in-conductor)). An interrupted turn is marked, and **one button resumes that chat or all of them** ([0.105.0](https://www.conductor.build/changelog/0.105.0-gpt-6-3-astra)). When a usage limit stops an agent, the chat may resume by itself after the reset (0.99.0, [release list](https://releasebot.io/updates/conductor)).
- **Feed.** No figures. The changelog shows where it hurt: memory that grew with every turn until a restart, and long chats that jumped to the top and scrolled back, both fixed in [0.90.0](https://www.conductor.build/changelog/0.90.0-conductor-for-ios); slow scrolling while the Mac is busy, fixed in [0.106.0](https://www.conductor.build/changelog/0.106.0-remote-control); a crash on a very large diff, fixed in [0.103.0](https://www.conductor.build/changelog/0.103.0-antigravity-in-conductor); crashes with very large chats, fixed in 0.102 ([release list](https://releasebot.io/updates/conductor)).
- **Worktrees.** One per workspace, from the newest base on the remote, with a setup script and a shared `.context` folder. It calls this “development isolation, not a security boundary” ([docs](https://www.conductor.build/docs/concepts/workspaces-and-branches)).
- **Conductors.** A long-running chat that starts workspaces, follows them and comes back only when a decision is needed; it is marked in the sidebar ([0.107.0](https://www.conductor.build/changelog/0.107.0-introducing-conductors)).
- **Review.** Comments on changed lines go to the agent; the view can be filtered by commit ([diff viewer](https://www.conductor.build/docs/reference/diff-viewer)). The Checks tab gathers git status, CI, deployments, review threads and to-dos, and open ones hold back the merge ([checks](https://www.conductor.build/docs/reference/checks)). “Ship it” opens the pull request, fixes CI and review remarks, then merges ([0.106.0](https://www.conductor.build/changelog/0.106.0-remote-control)).
- **Remote.** An iPhone is paired with the Mac by a QR code (same page).

## What people complain about

There is no public tracker. The fixes above are the best evidence: memory, jumps of the scroll, large chats, large diffs. I found no independent measurements.

## Take

1. “Resume all” after an interruption, and resuming after a usage limit.
2. Checks as one list of what stands between the work and the merge.
3. Agents that outlive an update.
4. The honest wording about isolation.

## Avoid

1. Features before a bounded feed: a year of releases went on fixing memory and jumps.
2. A product whose owner can switch it off: threads must stay readable without the app.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Workspace | A worktree, branch, terminal and chats per task | [docs](https://www.conductor.build/docs/concepts/workspaces-and-branches) |
| Conductor | A chat that runs other agents | [0.107.0](https://www.conductor.build/changelog/0.107.0-introducing-conductors) |
| Resume | Interrupted turns, one or all | [0.105.0](https://www.conductor.build/changelog/0.105.0-gpt-6-3-astra) |
| Resume after a limit | By setting, per chat or everywhere | [release list](https://releasebot.io/updates/conductor) |
| Survives an update | Local agents keep running | [0.103.0](https://www.conductor.build/changelog/0.103.0-antigravity-in-conductor) |
| Diff comments | Lines sent to the agent | [docs](https://www.conductor.build/docs/reference/diff-viewer) |
| Checks | CI, deployments, threads, to-dos | [docs](https://www.conductor.build/docs/reference/checks) |
| Ship it | Pull request, fixes, merge | [0.106.0](https://www.conductor.build/changelog/0.106.0-remote-control) |
| Remote control | iPhone paired with the Mac | [0.106.0](https://www.conductor.build/changelog/0.106.0-remote-control) |
| Several repositories | One workspace over a few | [changelog](https://www.conductor.build/changelog) |
| Spending | Context, limits and estimated cost | [release list](https://releasebot.io/updates/conductor) |
