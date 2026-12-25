# Grok Build (formerly Cursor)

Checked on 25.12.2026. Closed app, Electron (43.8.9 in a build of 20.12, [forum](https://forum.cursor.com/t/more-memory-used-more-freezing/181104)). Not installed, not run.

Cursor was renamed on 30.11.2026 after its purchase by SpaceX, and its Agents Window was rewritten ([announcement](https://grok.com/news/cursor-is-now-grok-build)). `grok-build-app` had 37,877 Homebrew installs in 30 days. In the Stack Overflow survey of 2026, 25.5% of people who use agents named Cursor ([data](https://survey.stackoverflow.co/2026/ai/data)). Prices were not checked.

## What is published

- **Agents and protocols.** Its own agent on several models. Sessions of Claude and Codex can be imported ([announcement](https://grok.com/news/cursor-is-now-grok-build)).
- **Processes.** Heavy work moved to worker threads, and the window no longer stands on the internals of VS Code. Agents over SSH go on working with the laptop closed (same page, vendor).
- **Feed and speed.** “Loads faster, uses less memory, and is 3x more responsive”; switching between long chats took up to a few seconds and “now feels instant” (same page). Vendor claims without a method.
- **Threads and worktrees.** Repositories and their agents in a sidebar; an agent may run in an isolated checkout; it can be moved from the cloud to the computer and back ([docs](https://docs.grok.com/build/agents-window/agent/agents-window)).
- **Review.** A diffs view to review, commit and manage pull requests (same docs).
- **Remote and mobile.** SSH hosts and the cloud beside the local machine; the phone app steers a session that runs on the computer (announcement).

## What people complain about

- [More memory used, more freezing](https://forum.cursor.com/t/more-memory-used-more-freezing/181104), 20.12.2026, version 3.35.11: the window stops responding. Staff confirmed on 21.12 that **it is a known problem when one chat becomes very long**, on new Macs too, and advised starting a new chat that refers to the old one.
- A report of 3.32.25 speaks of one worker per workspace, over 90 at launch, 16 GB in ten seconds, left behind after a forced quit. Seen as a search result and title, not opened.

So three weeks after a rewrite for speed, a long chat still freezes the window. A claim about the average says nothing about the longest chat.

## Take

1. Agents that go on when the laptop is closed, as an expectation and not as an extra.
2. Moving a running agent between places.
3. Import of sessions from other clients.

## Avoid

1. A process per workspace at launch: start one when a thread needs it.
2. Speed claims without a method. Ours name the chat length.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents Window | Repositories and agents in a sidebar, a thread beside | [docs](https://docs.grok.com/build/agents-window/agent/agents-window) |
| Isolated checkout | Each task has its own files | [docs](https://docs.grok.com/build/agents-window/agent/agents-window) |
| Cloud and back | An agent moves in both directions, `/in-cloud` | [docs](https://docs.grok.com/build/agents-window/agent/agents-window) |
| Diffs | Review, commit, pull requests | [docs](https://docs.grok.com/build/agents-window/agent/agents-window) |
| Projects | People and agents share one space | [announcement](https://grok.com/news/cursor-is-now-grok-build) |
| SSH agents | Keep working with the laptop closed | [announcement](https://grok.com/news/cursor-is-now-grok-build) |
| Phone | Steers a session on the computer | [announcement](https://grok.com/news/cursor-is-now-grok-build) |
| Import | Sessions of Claude and Codex | [announcement](https://grok.com/news/cursor-is-now-grok-build) |
