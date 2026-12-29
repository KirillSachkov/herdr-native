# herdr-native

An experiment: a native desktop environment for coding agents, written in Rust, grown from a fork of [herdr-app](https://github.com/herdrdev/herdr-app). Chats with every agent, threads, files, changes and terminals are drawn by GPUI and run without JavaScript. It succeeds when it does what the best such apps do and is visibly smoother and lighter than they are.

Outside this project: [herdr-kit](https://github.com/KirillSachkov/herdr-kit), the owner's mod for the ordinary Herdr. It stays in daily use, and changes to it are made there.

If `AGENTS.local.md` exists, read it too: where things are on this computer.

## Where to start

| Task | Start here |
| --- | --- |
| Any work | Its Issue and [the goal and principles](docs/agents/compass.md). What is proven and known gaps: [docs/native/plan.md](docs/native/plan.md) above its journal |
| Build, fix or change anything, merge upstream, release | The `pipeline` skill with [the settings](docs/agents/project-settings.md), both and the Issue read again after a compaction |
| Discuss or plan a change, a choice of behaviour, looks or scope | [Words and decisions](docs/agents/domain.md) |
| Record a task or an idea, take the next one | [Issue tracker](docs/agents/issue-tracker.md). A skill names a label such as `ready-for-agent` → [its label here](docs/agents/triage-labels.md) |
| What herdr-kit does and what of it is here already | [docs/native/parity.md](docs/native/parity.md): 400 KB, so read its head, then only the section of the task |
| How other apps solve something | `docs/native/research/` |
| Herdr's own code: building, the sandbox, platform rules | [docs/native/upstream-agents.md](docs/native/upstream-agents.md). Its rules on contributing, releasing and asking Can hold for upstream only |
| Change these instructions or a skill | `writing-for-agents`. Skills in `.agents/skills` are copies from the library: change them with `skill-library` |

## The owner's Herdr is running

This Mac runs the ordinary Herdr with herdr-kit all day, and the agent working here may itself be running inside it.

- Every run of a build has its own `HERDR_APP_HOME` and its own core session, in a scratch folder. UI is tried in the Linux sandbox or in a window of that separate home.
- `scripts/install-macos` (`just install`) replaces `~/Applications/Herdr.app` and the `herdr-app` command. Use it only after this app has its own name, bundle identifier, command, home folder and core session.
- `~/.config/herdr-app`, `~/.local/state/herdr-kit`, `~/.claude` and `~/.codex` are read only. Tests with sessions use made-up ones.
- End only the processes you started, by their id.
- A run is over when its core session is stopped (`hc server stop` with that run's `HC_SESSION`) and its scratch folder is deleted. Do both before you report, also after a failed run: a forgotten core keeps its folder forever.

## Rules

- The repository is public, its Issues and pictures too. Everything uses invented names: `shop`, `site`. Paths, project names and talks from the owner's computer stay out.
- `upstream` is Herdr's repository, for fetching. In a clone with both remotes `gh` takes upstream by itself, so an Issue would be filed there: before the first `gh` see that `gh repo set-default --view` prints `KirillSachkov/herdr-native`, otherwise run `gh repo set-default KirillSachkov/herdr-native`.
- Herdr's own files stay as upstream has them, but for small hooks marked `herdr-native:`. That keeps [merges](docs/native/architecture.md#merging-upstream) clean.
- Code taken from another project keeps its licence: name the source, the commit and the licence next to it and in `THIRD-PARTY-NOTICES`. Closed apps are studied through what they publish and how they behave.
- Speed and memory are claims with a number: the command, the machine, the build, before and after. A budget that is broken stops the feature.
- Reply to the owner and write commits in Russian. Code, comments and agent instructions are in English.

## Ask the owner first

Publishing a release or an installer, installing over the ordinary Herdr, writing to upstream (issues, pull requests), a paid or outside service, changing the repository's settings, deleting what you did not create.

## Where to write

| What changed | Where |
| --- | --- |
| What is proven, a known gap | `docs/native/plan.md` above the journal, in the same commit as the work. The next step is the Issue's |
| A decision of the owner, with its date and reason | `docs/native/decisions.md` |
| A choice made by an agent | the same file, section “Chosen by agents” |
| A capability of herdr-kit is carried over | `docs/native/parity.md`, in the same commit |
| Something learned about another app | `docs/native/research/`, with a link and a date |
| How this app is built | `docs/native/architecture.md` |
