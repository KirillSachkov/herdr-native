# Codex in the ChatGPT desktop app

Checked on 25.12.2026. The app is closed; the CLI and its app-server are Apache-2.0 ([openai/codex](https://github.com/openai/codex), read at commit `f8cc658`). Not installed, not run.

OpenAI's own client. The separate Codex app became a part of the ChatGPT desktop app in July 2026 (from a search summary of OpenAI's changelog, not opened as a page). Newest desktop build seen: 26.1209 of 10.12.2026 ([changelog](https://learn.chatgpt.com/docs/changelog?type=codex-app)). macOS and Windows. 107,343 Homebrew installs of `chatgpt` in 30 days, not all of them for Codex. Prices were not checked.

## 1. How it talks to the agent

Through `codex app-server`, JSON-RPC, the same door that is open to us. The README is worth more than the app itself:

- **Rejoining a running thread.** After `thread/resume` the server repeats `item/started` for unfinished items, with the streamed text and the last 20,000 characters of command output. A client can leave and return in the middle of a turn ([app-server:61](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L61-L69)).
- **Read state is durable and shared.** Each thread has the first unread turn and a revision. Marking as read needs the revision that was seen, so a result that arrived meanwhile stays unread ([app-server:221](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L221-L262), experimental).
- **Light history.** Pages may leave out images and the output of successful commands and fetch them on demand ([app-server:1322](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L1322-L1340), experimental). Compact facts per turn exist without the items ([app-server:103](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L103-L137)).
- `thread/rollback` is gone, `thread/revert` replaces it ([app-server:956](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L956-L965)).
- A prompt from another thread or from a schedule is marked as such in history ([app-server:79](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L79-L101)).

## 2. Processes and recovery

Closed; only effects are visible. A steering message that failed goes back to the queue, and a worktree that may be incomplete keeps its last good snapshot (26.1209, [changelog](https://learn.chatgpt.com/docs/changelog?type=codex-app)).

## 3. Feed and speed

No published figures. From issues: a tiny “thinking” spinner cost about 70% of the GPU and 1.5 W on an M4 Pro ([#16857](https://github.com/openai/codex/issues/16857), body read). Older history of long threads is fetched on demand since 26.928 (search summary, not opened).

## 4. Threads and worktrees

[Documentation of worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees):

- A managed worktree is disposable and belongs to one chat. The 15 most recent are kept; the number can be changed.
- Before deletion a snapshot is saved, and reopening the chat offers to restore it. Pinned chats and running ones are never cleaned.
- **Handoff** moves a chat with its code between the main checkout and its worktree. Ignored files do not travel unless `.worktreeinclude` lists them.

## 5. Review of changes

[Documentation of review](https://learn.chatgpt.com/docs/code-review):

- Scopes: unstaged, staged, commit, branch, **last turn**. In projects of several repositories “last turn” covers all.
- Comments on lines, then one message that tells Codex to address them.
- Stage, unstage or revert the whole diff, a file or a hunk.
- Pull requests: description, files, comments, checks, viewed files, stacks, submitting a review. An unfinished comment is restored as a draft (26.1209).

## 6. Remote and mobile

The ChatGPT phone app starts, continues and approves work on a paired computer (search summary, not opened).

## 7. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#16857](https://github.com/openai/codex/issues/16857) | The spinner that heats the GPU | Body |
| [#20214](https://github.com/openai/codex/issues/20214) | Freezes on Windows when a chat is opened or switched | Body |
| [#28224](https://github.com/openai/codex/issues/28224) | Feedback logs in SQLite wrote at a rate of about 640 TB a year; fixed in 0.142 and 0.143 | Body |
| [#25719](https://github.com/openai/codex/issues/25719) | A macOS security service at full load | Body |
| [#11956](https://github.com/openai/codex/issues/11956) | Several repositories in one project | Title |
| [#10599](https://github.com/openai/codex/issues/10599) | Choosing where worktrees are kept | Title |

## Take

1. Rejoining in the middle of an item, read state with a revision, deferred output: use them in our Codex driver, and shape our own server the same way.
2. “Last turn” as a scope of the diff.
3. Handoff between the checkout and a worktree as one action.
4. Snapshot, then delete, then offer to restore.
5. A failed steering message returns to the queue.

## Avoid

1. An endless animation outside a budget.
2. Logs written on every event without a cap.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Managed worktree | One per chat, 15 kept, snapshot before removal | [docs](https://learn.chatgpt.com/docs/environments/git-worktrees) |
| Handoff | Chat and code move between checkout and worktree | [docs](https://learn.chatgpt.com/docs/environments/git-worktrees) |
| Diff scopes | Unstaged, staged, commit, branch, last turn | [docs](https://learn.chatgpt.com/docs/code-review) |
| Line comments | Collected, then sent with a message | [docs](https://learn.chatgpt.com/docs/code-review) |
| Hunk actions | Stage, unstage, revert | [docs](https://learn.chatgpt.com/docs/code-review) |
| Pull request review | Comments, checks, viewed files, stacks | [docs](https://learn.chatgpt.com/docs/code-review) |
| Steering | A message during the turn; a failed one goes back to the queue | [changelog](https://learn.chatgpt.com/docs/changelog?type=codex-app) |
| Rejoin | Unfinished items are replayed | [README](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L61-L69) |
| Unread | First unread turn, same in every client | [README](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L221-L262) |
| Fork | Also into a new worktree | [changelog](https://learn.chatgpt.com/docs/changelog?type=codex-app) |
| Agent review | `review/start` on the thread | [README](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L482-L488) |
| Automations | Scheduled prompts, marked in history | [README](https://github.com/openai/codex/blob/f8cc658d4616a071489aa0d2d67a04b57cb20412/codex-rs/app-server/README.md?plain=1#L79-L101) |
