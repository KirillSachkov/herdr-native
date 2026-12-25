# Claude Code desktop

Checked on 25.12.2026 from [the documentation](https://code.claude.com/docs/en/desktop) and public issues. Closed app, Electron. Not installed, not run. macOS, Windows, Linux (beta). Runs Claude only. 99,994 Homebrew installs of `claude` in 30 days, not all of them for the Code tab. Prices were not checked.

It is the reference for what people expect of a Claude chat, and the best documented of the closed apps. Unless another link is given, behaviour below comes from that one documentation page.

## 1. Agent, processes, recovery

- Carries its own copy of Claude Code. A session runs locally, in the cloud, over SSH or in WSL.
- Shares `CLAUDE.md`, settings, skills and memory with the CLI; a CLI session can be moved in with `/desktop`.
- How processes are kept is not published. Advice for trouble is to restart the app.

## 2. Feed

- Three views of one transcript: normal, thinking, verbose (Ctrl+O).
- Subagents and background tasks have a pane of their own.
- **Side chat** (Cmd+; or `/btw`): a question about the session that does not enter its context.
- A meter of context use.
- No published figures of speed or memory.

## 3. Threads and worktrees

- A session gets its own worktree under `.claude/worktrees/`; `.worktreeinclude` lists ignored files to copy.
- A session archives itself when its pull request is merged.
- Claude can list, read and message other sessions of the app.
- Sessions open side by side; panes (chat, diff, browser, terminal, files, plan, tasks, subagent) are arranged freely and can become windows.

## 4. Review of changes

- A counter such as “+12 -1” opens the diff.
- **Comments on lines are collected and sent all at once** (Cmd+Enter).
- `/code-review` returns a card of findings with “Walk through” and “Apply fixes”.
- For a pull request: fix failing checks automatically, merge when ready.
- After an edit Claude checks its work in the built-in browser if the project's launch file allows it.

## 5. Remote and mobile

Remote Control lets a phone or a browser continue a local session. SSH sessions run on the remote machine.

## 6. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#50980](https://github.com/anthropics/claude-code/issues/50980) | 143 GB of memory in a long session with several subagents (April, closed) | Body |
| [#76588](https://github.com/anthropics/claude-code/issues/76588) | 119 GB after a dev server started in the preview (July, closed) | Body |
| [#51089](https://github.com/anthropics/claude-code/issues/51089) | 36 GB, two crashes in half an hour after an update (April, closed) | Body |
| [#79999](https://github.com/anthropics/claude-code/issues/79999) | With about 35 saved sessions the window stutters and needs five minutes to appear, Windows (July, closed) | Body |
| [#55149](https://github.com/anthropics/claude-code/issues/55149) | Typing delayed by 100–200 ms: 88 MB in LocalStorage is synchronised on the UI thread, Windows (April, closed) | Body |

These are single reports, closed since; whether the causes are fixed was not checked. They show the shape of failure: **the number of sessions and their stored state reach the thread that handles typing.**

## Take

1. Comments on a diff as one batch.
2. The side chat.
3. Three densities of one transcript under one key.
4. Archiving on merge.
5. A review as a card of findings with actions.

## Avoid

1. Session state in a store that the UI thread reads or writes.
2. Start-up work that grows with the number of saved sessions.
3. Memory without a ceiling: our budget test needs a long session with subagents.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Permission modes | Manual, accept edits, plan, auto, bypass | [docs](https://code.claude.com/docs/en/desktop) |
| Environments | Local, cloud, SSH, WSL | [docs](https://code.claude.com/docs/en/desktop) |
| Worktree per session | Made automatically, with a list of files to copy | [docs](https://code.claude.com/docs/en/desktop) |
| Diff comments | Sent together | [docs](https://code.claude.com/docs/en/desktop) |
| Code review card | Walk through, apply fixes | [docs](https://code.claude.com/docs/en/desktop) |
| Checks of a pull request | Fix failures, merge when ready | [docs](https://code.claude.com/docs/en/desktop) |
| Browser pane | Runs the dev server; Claude checks its own work | [docs](https://code.claude.com/docs/en/desktop) |
| Side chat | Outside the context of the session | [docs](https://code.claude.com/docs/en/desktop) |
| Split view and windows | Panes are dragged, sessions side by side | [docs](https://code.claude.com/docs/en/desktop) |
| Transcript views | Normal, thinking, verbose | [docs](https://code.claude.com/docs/en/desktop) |
| Sessions that talk | List, read, message other sessions | [docs](https://code.claude.com/docs/en/desktop) |
| Archive on merge | Automatic, by setting | [docs](https://code.claude.com/docs/en/desktop) |
| Scheduled tasks | Local or remote | [docs](https://code.claude.com/docs/en/desktop) |
| iOS Simulator pane | The app under work beside the chat | [docs](https://code.claude.com/docs/en/desktop) |
| Remote Control | Continue from a phone or a browser | [docs](https://code.claude.com/docs/en/desktop) |
