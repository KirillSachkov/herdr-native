# Paseo

Research page on [getpaseo/paseo](https://github.com/getpaseo/paseo), checked on 25.12.2026 at commit `cefff3c`. Apache-2.0. A Node daemon with clients for desktop (Electron), phone, web and terminal. Not run. 28.9k stars, 7,424 Homebrew installs in 30 days. Free.

Its internal documents are the best written account of streaming and of agent processes I found in this field.

## 1. Agents and processes

- Agents: Claude Code, Codex, Copilot, OpenCode, Pi, Antigravity, Mistral Vibe, Muse Code. Claude through its SDK, Codex through the app-server, others over ACP or their own servers ([architecture:14](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md?plain=1#L14-L43)).
- Terminals live in a separate worker that survives restarts, crashes and upgrades of the daemon ([architecture:69](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md?plain=1#L69-L70)).
- **An idle agent process is stopped after an hour** and resumed by the next prompt. Running turns, open permissions, queued messages, background work and subscribers forbid it, and a provider may veto; a veto never expires ([agent-lifecycle:53](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L53-L70)).
- Resuming interrupted agents after a restart is a setting, off by default, four at a time ([agent-lifecycle:15](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L15-L34)).
- If an interrupt is not confirmed, no new work is accepted, or the session would split in two ([agent-lifecycle:119](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L119-L125)).

## 2. Feed and streaming

- The daemon sends at most one message per 60 ms for each agent, the first at once ([agent-stream-performance:11](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-stream-performance.md?plain=1#L11)). The client holds the whole text, and only the drawn part is paced.
- A streaming message is cut into closed blocks and a tail; closed parts are sealed at 2,000 characters ([:59](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-stream-performance.md?plain=1#L59)). Link definitions and HTML fall back to drawing the whole ([:62](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-stream-performance.md?plain=1#L62)).

Their measurement (August 2026, web client, a real agent, about 8.5 s, [:72](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-stream-performance.md?plain=1#L72-L79)):

| | Drawn on arrival | Paced |
| --- | --- | --- |
| Frames in which text moved | 6% | 87% |
| Gap between updates, median | 317 ms | 17 ms |
| Gap between updates, 95th percentile | 383 ms | 17 ms |

- History is a log that is only added to; a rewind marks rows as retired and keeps them. A client holds an epoch (the identity of the stored history) and a sequence. If the epochs differ, it asks from its own cursor and gets a fresh tail, and is not left on old history ([timeline-sync:37](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/timeline-sync.md?plain=1#L37-L62), [:102](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/timeline-sync.md?plain=1#L102-L105)). One item is capped at 64 KiB for tools and 256 KiB for others ([:18](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/timeline-sync.md?plain=1#L18-L22)).
- A separate mark shows “no turn is running, waiting for N” ([running-indicators:27](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/running-indicators.md?plain=1#L27-L36)).

## 3. Threads, review, remote

- Worktree per agent; agents may create worktrees and start other agents across providers ([README:44](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/README.md?plain=1#L44-L45)).
- Diffs are reviewed in the app ([README:53](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/README.md?plain=1#L53)).
- Remote access through a relay with end-to-end encryption, no open ports ([architecture:43](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md?plain=1#L43)).

## 4. What people complain about

| Issue | What | Read |
| --- | --- | --- |
| [#7760](https://github.com/getpaseo/paseo/issues/7760) | The daemon freezes after Codex turns, killed three times in an hour (a beta, open) | Body |
| [#1937](https://github.com/getpaseo/paseo/issues/1937) | Claude processes left behind, about 240 MB each (July, closed) | Body |
| [#3363](https://github.com/getpaseo/paseo/issues/3363) | Claude is always started with permission checks off, whatever mode is chosen (open) | Body |
| [#11589](https://github.com/getpaseo/paseo/issues/11589) | Agents wake each other (closed) | Title |
| [#6706](https://github.com/getpaseo/paseo/issues/6706) | Archived workspaces return (open) | Title |

## Take

1. The numbers above as a test of smoothness: share of frames that move text, and the gap between updates.
2. Epoch and sequence for history, with retired rows. Orca does the same, see [orca.md](orca.md).
3. Collection of idle processes with a written list of reasons not to.
4. No new work after an unconfirmed stop.
5. The mark “waiting for N”.

## Avoid

1. One worker for all agents: one frozen turn stops everything.
2. Asking for wide rights and hiding it under a narrower mode.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Eight, by their own protocols | [architecture](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md) |
| Clients | Desktop, phone, web, terminal on one daemon | [README](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/README.md?plain=1#L42) |
| Terminals | Survive the daemon | [architecture](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md?plain=1#L69-L70) |
| Idle collection | One hour, resumed by a prompt | [lifecycle](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L53-L60) |
| Resume after restart | Off by default | [lifecycle](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L15-L34) |
| Orchestration | Agents start and message agents | [README](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/README.md?plain=1#L45) |
| Fork from a message | By epoch and sequence | [timeline-sync](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/timeline-sync.md?plain=1#L146-L152) |
| Relay | Encrypted from end to end | [architecture](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/architecture.md?plain=1#L43) |
| Auto-archive | An agent may archive itself after its turn | [lifecycle](https://github.com/getpaseo/paseo/blob/cefff3cdf82887b5731b6ffdde55a472b497bf18/docs/agent-lifecycle.md?plain=1#L316) |
