# herdr-native

An experiment: a native desktop environment for coding agents, written in Rust, grown from a fork of [herdr-app](https://github.com/herdrdev/herdr-app). Chats with every agent, threads, files, changes and terminals are drawn by GPUI and run without JavaScript. It succeeds when it does what the best such apps do and is visibly smoother and lighter than they are.

Outside this project: [herdr-kit](https://github.com/KirillSachkov/herdr-kit), the owner's mod for the ordinary Herdr. It stays in daily use, and changes to it are made there.

If `AGENTS.local.md` exists, read it too: where things are on this computer.

## Where to start

| Task | Read first |
| --- | --- |
| Any work | [docs/native/plan.md](docs/native/plan.md): the stage, what is proven, the next step |
| What the owner asked for, what counts as done | [docs/native/brief.md](docs/native/brief.md) |
| A choice of behaviour, looks or scope | [docs/native/decisions.md](docs/native/decisions.md) |
| What herdr-kit does and what of it is here already | [docs/native/parity.md](docs/native/parity.md): 400 KB, so read its head, then only the section of the task |
| How other apps solve something | `docs/native/research/` |
| Herdr's own code: building, the sandbox, platform rules | [docs/native/upstream-agents.md](docs/native/upstream-agents.md). Its rules on contributing, releasing and asking Can hold for upstream only |

## The owner's Herdr is running

This Mac runs the ordinary Herdr with herdr-kit all day, and the agent working here may itself be running inside it.

- Every run of a build has its own `HERDR_APP_HOME` and its own core session, in a scratch folder. UI is tried in the Linux sandbox or in a window of that separate home.
- `scripts/install-macos` (`just install`) replaces `~/Applications/Herdr.app` and the `herdr-app` command. Use it only after this app has its own name, bundle identifier, command, home folder and core session.
- `~/.config/herdr-app`, `~/.local/state/herdr-kit`, `~/.claude` and `~/.codex` are read only. Tests with sessions use made-up ones.
- End only the processes you started, by their id.
- A run is over when its core session is stopped (`hc server stop` with that run's `HC_SESSION`) and its scratch folder is deleted. Do both before you report, also after a failed run: a forgotten core keeps its folder forever.
- Every build uses the one `target/`. After a stage is finished and `du -sh target` shows over 20 GB, run `cargo clean`.

## Rules

- The repository is public. Code, tests, pictures and commits use invented names: `shop`, `site`. Paths, project names and talks from the owner's computer stay out.
- Code taken from another project keeps its licence: name the source, the commit and the licence next to it and in `THIRD-PARTY-NOTICES`. Closed apps are studied through what they publish and how they behave.
- Speed and memory are claims with a number: the command, the machine, the build, before and after. A budget that is broken stops the feature.
- Format with `scripts/check-native --fix`: it leaves Herdr's own files as upstream has them, which keeps merges clean.
- `upstream` is Herdr's repository, for fetching. Work goes to `master` of `origin`.
- Reply to the owner and write commits in Russian. Code, comments and agent instructions are in English.

## Ask the owner first

Publishing a release or an installer, installing over the ordinary Herdr, writing to upstream (issues, pull requests), a paid or outside service, changing the repository's settings, deleting what you did not create.

## Where to write

| What changed | Where |
| --- | --- |
| A task or an idea | An Issue, its labels and rules: `docs/agents/issue-tracker.md` |
| The state of the work, the next step | `docs/native/plan.md`, in the same commit as the work |
| A decision of the owner, with its date and reason | `docs/native/decisions.md` |
| A capability of herdr-kit is carried over, or herdr-kit got a new one | `docs/native/parity.md`, in the same commit |
| A choice made by an agent | the same file, section “Chosen by agents” |
| Something learned about another app | `docs/native/research/`, with a link and a date |
| How this app is built | `docs/native/architecture.md` |
