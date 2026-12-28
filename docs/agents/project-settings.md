# Project settings

The `pipeline` skill holds the order of work. Here is what this project decides. The main branch is `master`.

| Question | Here |
| --- | --- |
| Merge | Waits for the owner's «вливай» |
| After the merge | Nothing: `master` is the working version, [nobody uses a build](#release) |
| Delivery | Main: a task branch, rebased on fresh `origin/master`, then `git push origin HEAD:master` as a fast-forward. A rebase without conflicts keeps the review and the verification; repeat the checks when it brought code. Push a finished change once: each push cancels the CI of the one before. A commit that touches `.github/workflows` needs the login of `gh`: `git -c credential.helper= -c credential.helper='!gh auth git-credential' push origin HEAD:master` |
| Workplace | [One builder at a time](#workplace) |
| Checks | [Below](#checks) |
| CI | [Two workflows](#ci), 15–35 minutes |
| Verification | `verify-app` with [verify.md](verify.md) |
| Tests | [testing.md](testing.md) |
| Implementers of a spec | One at a time that builds: in the checkout, on its own branch from the integration branch, merged before the next starts. Beside it up to two whose tickets need no build, in worktrees |
| Shared between sessions | `target/`; the two slots for heavy commands of this Mac, `agent-heavy --status`; the owner's Herdr, [never touched](../../AGENTS.md#the-owners-herdr-is-running) |

## Workplace

A build takes 25–60 GB, so there is one `target/`, in the primary checkout, and whoever builds works there on a task branch.

- The checkout has uncommitted files, commits that are not on `origin/master` and not on a pushed branch of a `waiting` Issue, or a `cargo` at work → another session holds it. Leave its files, branch and `target/`: two builds in one `target/` also swap the engine under each other's tests. Take a task that needs no build, or tell the owner the checkout is held and wait.
- A change without a build, such as documents, scripts or instructions, goes into a worktree `~/Worktrees/herdr-native/<task>` at any time.
- The owner wants a second build at once → such a worktree with its own `target/`, when `df -h ~` shows 80 GB free. `git submodule update --init` first: the terminal library is a submodule.

## Checks

`export RUSTUP_TOOLCHAIN=1.95.0`, the version of CI: another clippy finds other things. `herdr-app` needs Zig 0.16.0 on `PATH` or named in `ZIG`, the scripts need Bun.

| Changed | Run |
| --- | --- |
| Any Rust | `scripts/check-native --fix` formats our files alone, where a plain `cargo fmt` rewrites Herdr's. Then `agent-heavy -- scripts/check-native --cost`: formatting, clippy, tests in both themes, budgets. The budgets are checked only here, a shared runner is too uneven for them |
| `src/`, `crates/herdr-shell`, `crates/ghostty-sys`, `vendor/` | Also `agent-heavy -- cargo test --locked -p herdr-app --features native --bin herdr-app`; terminals: `agent-heavy -- scripts/test-native-terminal` |
| `defaults/`, `api/`, `scripts/*.ts` | `bun install --frozen-lockfile && bun run test:scripts`, two minutes, no build |
| Installing, updating, packaging, `crates/refresh` | Also `agent-heavy -- scripts/test-native-updates` |
| Phone, SSH, WSL, Windows | Also the script of [testing.md](testing.md) that covers it. What only CI can run is judged there |
| `bench/window` | `scripts/test-native-window --self-test` |
| Dependencies | Also `bun scripts/notices.ts`, which needs `cargo-about` 0.9.3, and commit `THIRD-PARTY-NOTICES` |
| Only text | `git diff --check` |

## CI

`native` holds our crates, `ci` the app this fork grew from. A push that changes only `docs/native/` or `AGENTS.md` starts neither.

```sh
for w in native ci; do gh run list --workflow $w.yml --commit "$(git rev-parse HEAD)" --json databaseId,status,conclusion; done
gh run view <id> --json jobs --jq '.jobs[] | [.name, .conclusion] | @tsv'
```

Judge the jobs, not the run:

- A Mac job that is `cancelled` after 15 minutes without a step never got a runner. It says nothing about the change and still turns the run red: the checks above on this Mac stand in for it. Name it in the report.
- A job that failed before your commit in the same step is not yours: name it. A new failure is.

## Routes

Always full here, besides the common list:

- the journal and its migrations, `crates/engine/src/journal*`: it holds a person's only copy of a chat;
- hosts, recovery and whatever ends a process: `host*`, `kin*`, `chat*` of the engine;
- the wire between window, engine and hosts, `crates/talk/src/wire*`: programs of two versions meet during an update;
- installing, updating, rollback and packaging;
- phone access, pairing, SSH, private forms, and the access level an agent gets;
- a merge of upstream and patches in `vendor/`.

“Contracts other programs rely on” means here the wire, the `kit` command, what installed panels are given, the protocol of the phone and `api/`.

## The owner decides also

- Dropping an ability of herdr-kit, or doing it differently from its agreed look.
- Raising a [budget](../native/architecture.md#budgets).
- Taking what [features.md](../native/research/features.md) marks `ask` or `no`.
- Everything under [Ask the owner first](../../AGENTS.md#ask-the-owner-first).

## Release

There is none: `master` is the working version, and nobody uses a published build. The workflow that signs and publishes one was removed with Herdr's `release.yml`, while [the installer](../native/updates.md) accepts only signed packages. «Выпусти» → say this and ask whether to build the release workflow.

A copy for the owner to try, which installs nothing: `agent-heavy -- scripts/try-native`, with imports as in [the trial](../native/architecture.md#temporary-mac-trial-with-local-agents). Its agents are the real ones and cost money.

## Clean up

- What you started, by [verify.md](verify.md); `.evidence/`; the folders `/tmp/hn-*` of your own runs. A trial `/tmp/hn-trial.*` may hold the owner's work: leave it.
- In the checkout: `git switch master && git merge --ff-only origin/master`, then `git branch -d <branch>`. A worktree: `git worktree remove ~/Worktrees/herdr-native/<task>`, with `--force` when it had the submodule.
- After a finished stage, when `du -sh target` shows over 20 GB and nobody builds: `cargo clean`.
