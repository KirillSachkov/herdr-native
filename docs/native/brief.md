# Assignment

Given by the owner on 25.12.2026. In his words: fork Herdr as a separate experimental project; rewrite the whole engine, everything native, everything in Rust; first research fully how Orca, T3 Code, bb and the best of today's agent environments work; take the best of them and write all of their capabilities natively, working well with all agents; everything very smooth, fast and light on memory.

He added the same day: everything the mod herdr-kit does today is carried over natively, all of its capabilities at the least; everything is checked by tests; the highest quality of development.

The stages and budgets below were proposed by an agent to carry that out. Change them when the facts say so, and write why in `decisions.md`.

## Result

One app where a person runs many coding agents at once: opens threads, talks to any agent, sees what each does and what waits for them, reviews files and changes, uses terminals. The chat, the lists, the panels and the engine are Rust; the owner can use it for a day of work in place of Herdr with herdr-kit.

**Parity** with herdr-kit is the floor of the result; the best of Orca, T3 Code, bb and the others comes on top of it.

## Parity

[parity.md](parity.md) holds one row per capability of herdr-kit at a fixed commit: what the person sees and does, where it is in herdr-kit, the name of the test that checks it here, the state.

- **Sources**: `docs/guide.md`, `threads.md`, `architecture.md`, `mobile.md`, `windows.md`, `CHANGELOG.md`, `bindings.js`, the command `kit`, the skills in `herdr/agent/skills`, every agent of `src/acp/known.rs`, and the code and tests themselves, since the documents leave things out.
- **Complete** when every module of `herdr/mods/kit/` and `src/` and every test in `tests/` has a row, or a reason why it needs none. Only the owner drops a capability.
- **Kept fresh**: herdr-kit goes on changing. Before a stage ends, go through its commits since the one named in `parity.md` and move that name forward.
- **A row is closed** when an automatic test covers the behaviour and goes red without it, and what can be seen was checked with a mouse in a separate window or the sandbox, in the light and the dark theme.

## Quality

- Logic is apart from drawing and is tested without a window. The tests of herdr-kit are a ready description of behaviour: port them.
- Agent protocols are tested on stand-in agents, with failures and a restart in the middle of an answer.
- Speed and memory have thresholds that turn a check red.
- CI of the fork runs this project's checks: tests, clippy without warnings, formatting. Nothing is published from it.

## Stages

Go through them without waiting for approval. Each ends with a commit, a push and an updated `plan.md`.

1. **Baseline.** The untouched fork builds and its tests run on this Mac. Measured on one scenario, with the same made-up data: Herdr with herdr-kit, and Orca, T3 Code and bb as far as they can be run apart from the owner's data. Numbers: memory of all processes at rest and with 10 live threads, processor at rest, cold start, frame time while a long chat scrolls and an answer streams, time to switch threads. Done when the command that repeats each number is in the repository, and what could not be measured is named.
2. **Research.** Read the sources of Orca, T3 Code and bb at a fixed commit, then the other strong apps of today, open and closed; find out which those are now. For each: how it talks to agents, processes and their life, what it keeps on disk and how it recovers, the feed and streaming, threads and worktrees, review of changes, remote and mobile, and what people complain about. Done when `research/` has a page per app with links to lines of code or documents, and `research/features.md` lists every capability found in any of them, with who does it best, whether we take it, and the priority.
3. **Architecture.** What stays of Herdr, what is replaced, what goes. Decide with reasons and measurements: the engine inside the app's process or beside it, so that agents survive the window; the store; the one model of a conversation for all agents; the virtual feed; the fate of the JavaScript mods; how far upstream can still be merged. Try the riskiest part as a small prototype first: a chat of thousands of turns that scrolls while it streams. Done when `architecture.md` is written, the prototype has numbers, and budgets are set in it for each figure of stage 1, better than the best app measured.
4. **First usable slice.** A thread with Claude Code and with Codex from beginning to end: new, streamed answer, tools, permissions, questions, stop, queue, restart of the app in the middle of an answer. Done when it passes with stand-in agents in tests and with the real ones once, within the budgets.
5. **Parity first, then everything else by the priority in `features.md`.** Other agents over ACP; the list of threads, children, handoff, search; files, changes and comments; terminals beside a thread; keys; look, motion, languages; pages in the panel. Each capability arrives whole: behaviour, a test, a check with a mouse, the budgets still kept. Done when every row of `parity.md` is closed or dropped by the owner, and the same holds for what `features.md` marks as taken.
6. **A build to try.** Its own name, icon, identifier, command and home, installed beside Herdr. Ask the owner before installing.

## What to begin with

- [herdr-kit](https://github.com/KirillSachkov/herdr-kit): a working engine in Rust for Claude Code, Codex and 14 agents over ACP, with stand-in agents, load tests and a bench. Its `docs/architecture.md` and `docs/threads.md` hold what was learned about protocols. The engine here is designed anew; proven parts of that code may be carried over, it is the owner's own, MIT.
- Its `docs/decisions.md`: the owner's choices of behaviour and looks. They hold here too, unless this assignment says otherwise. Where it excludes something that other apps have (commits, a browser), mark it in `features.md` as a question to the owner and go on with the rest.
- Sources: [stablyai/orca](https://github.com/stablyai/orca), [pingdotgg/t3code](https://github.com/pingdotgg/t3code), [get-bb/bb](https://github.com/get-bb/bb), all MIT on 25.12.2026. Clone them outside this repository.
- Upstream asked for Rust 1.95.0 and Zig 0.16.0 on 25.12.2026.
