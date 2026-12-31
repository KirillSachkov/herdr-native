# Project settings

The `pipeline` skill holds the order of work. Here is what this project decides. The main branch is `master`.

| Question | Here |
| --- | --- |
| Stage | Draft: nobody works in a build yet |
| Merge | **Show by default** for «сделай» and «реализуй». After checks, review and verification, show the result and evidence, set [`waiting`](issue-tracker.md) and stop before merging. On «сделай и влей» or «вливай», merge the checked change without asking again. The [trial](https://github.com/KirillSachkov/herdr-native/issues/9) still needs owner acceptance |
| Goal and principles | [compass.md](compass.md) |
| After the merge | Pushing `master` starts [CI](#ci). Updating a checkout makes its instructions available to new sessions there. No automatic installation, deployment or [release](#release). Delivery ends on `master` after green `native`, even for a draft |
| Delivery | Main: a task branch, rebased on fresh `origin/master`, then `git push origin HEAD:master` as a fast-forward. A rebase without conflicts keeps the review and the verification; repeat the checks when it brought code. Push a finished change once: each push cancels the previous `native` run. A commit that touches `.github/workflows` needs the login of `gh`: `git -c credential.helper= -c credential.helper='!gh auth git-credential' push origin HEAD:master` |
| Workplace | [One builder at a time](#workplace) |
| Checks | [Below](#checks) |
| CI | [Close on green `native`](#ci) after the push. Full `ci` runs overnight or by hand |
| Verification | `verify-app` with [verify.md](verify.md) |
| Tests | [testing.md](testing.md) |
| Work of several tasks | A queue: one task, one thread, one builder, merged before the next starts. No specs with implementers here: one `target/` lets only one agent build |
| Shared between sessions | `target/`; the two slots for heavy commands of this Mac, `agent-heavy --status`; the owner's Herdr, [never touched](../../AGENTS.md#the-owners-herdr-is-running) |

## Workplace

A build takes 25–60 GB, so there is one `target/`, in the primary checkout, and whoever builds works there on a task branch.

- The checkout has uncommitted files, commits that are not on `origin/master` and not on a pushed branch of a `waiting` Issue, or a `cargo` at work → another session holds it. Leave its files, branch and `target/`: two builds in one `target/` also swap the engine under each other's tests. Take a task that needs no build, or tell the owner the checkout is held and wait.
- On Show, or when you hand over a finished task, everything is on a pushed branch, the card's text is on the Issue, and the checkout is back on a clean `master`.
- A change without a build, such as documents, scripts or instructions, goes into a worktree `~/Worktrees/herdr-native/<task>` at any time.
- The owner wants a second build at once → such a worktree with its own `target/`, when `df -h ~` shows 80 GB free. `git submodule update --init` first: the terminal library is a submodule.

## Checks

`export RUSTUP_TOOLCHAIN=1.95.0`, the version of CI: another clippy finds other things. `herdr-app` needs Zig 0.16.0 on `PATH` or named in `ZIG`, the scripts need Bun.

While working run only the tests of what you touch: `cargo test --locked -p <crate> <name>`. The table is for once, on the last commit before the merge; after a fix from the review repeat only what the fix touched.

| Changed | Run |
| --- | --- |
| Any Rust | `scripts/check-native --fix` formats our files alone, where a plain `cargo fmt` rewrites Herdr's. Then `agent-heavy -- scripts/check-native --cost`: formatting, clippy, tests, budgets. The dark theme runs here when drawing differs from `origin/master`, Linux in CI always runs both. The budgets are checked only here, a shared runner is too uneven for them |
| `src/`, `crates/herdr-shell`, `crates/ghostty-sys`, `vendor/` | Also `agent-heavy -- cargo test --locked -p herdr-app --features native --bin herdr-app`; terminals: `agent-heavy -- scripts/test-native-terminal` |
| `defaults/`, `api/`, `scripts/*.ts` | `bun install --frozen-lockfile && bun run test:scripts`, two minutes, no build |
| Installing, updating, packaging, `crates/refresh` | Also `agent-heavy -- scripts/test-native-updates` |
| Phone, SSH, WSL, Windows | Also the script of [testing.md](testing.md) that covers it. What only CI can run is judged there |
| `bench/window` | `scripts/test-native-window --self-test` |
| Dependencies | Also `bun scripts/notices.ts`, which needs `cargo-about` 0.9.3, and commit `THIRD-PARTY-NOTICES` |
| Workflows | `actionlint .github/workflows/*.yml` (compare existing diagnostics with the base) and exercise changed conditions |
| Only text | `git diff --check` |

## CI

Every push to `master` starts `native` on Linux and Windows. Check macOS locally before pushing when the change needs it.
After delivery, **close the Issue when `native` succeeds for the pushed commit**. Include the run in the result.
Wait also for any manual checks required to prove that Issue. The scheduled `ci` never holds an Issue open.
The [trial](https://github.com/KirillSachkov/herdr-native/issues/9) still waits for the owner.

```sh
gh run list --workflow native.yml --event push --commit "$(git rev-parse HEAD)" --json databaseId,status,conclusion
gh run watch <id> --exit-status
```

If cancelled by a newer push, verify the newer head contains the change and follow its run.
A missing run or a cancellation alone proves nothing.

At 00:17 UTC `ci` checks the whole app on Linux and Windows if `master` changed since the previous completed night run.
The first night runs in full. To run it immediately even on an unchanged branch, use `gh workflow run ci.yml --ref master`.

**Red means a fault.** Inspect `gh run view <id> --log-failed` and repair the fault before the next change lands.
A failed night run opens a separate `todo` Issue. Keep the affected area out of releases until explained.
A test leaves only with the reason why nobody needs it.

The Mac jobs start by hand, before a release and when a change touches what only they show: the package on Intel, the phone simulator, the hidden window and the clipboard of a clean macOS. Routine pushes need neither.

```sh
for w in native ci; do gh workflow run $w.yml --ref <branch> -f mac=true; done
```

GitHub often has no free Mac and cancels such a job after 15 minutes without a step: only this red says nothing about the change. Start it again later.

## Routes

Full here even in a draft, besides the common list, because it can lose a chat or send it to the wrong agent:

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
- Publishing a release or an installer, installing over the ordinary Herdr, writing to upstream (issues, pull requests), a paid or outside service, changing the repository's settings, deleting what you did not create.

## Release

Release, install or deploy only on an explicit request for that action. «Влей без выпуска» allows the checked merge here. If a merge would automatically publish a build, stop before merging under that restriction.

There is no release workflow. `master` is the working version, and nobody uses a published build. The workflow that signs and publishes one was removed with Herdr's `release.yml`, while [the installer](../native/updates.md) accepts only signed packages. «Выпусти» → say this and ask whether to build the release workflow. It takes a commit whose [Mac jobs](#ci) are green.

A copy for the owner to try, which installs nothing: `agent-heavy -- scripts/try-native`, with imports as in [the trial](../native/architecture.md#temporary-mac-trial-with-local-agents). Its agents are the real ones and cost money.

## Clean up

- What you started, by [verify.md](verify.md); `.evidence/`; the folders `/tmp/hn-*` of your own runs. A trial `/tmp/hn-trial.*` may hold the owner's work: leave it.
- In the checkout: `git switch master && git merge --ff-only origin/master`, then `git branch -d <branch>`. A worktree: `git worktree remove ~/Worktrees/herdr-native/<task>`, with `--force` when it had the submodule.
- After a finished stage, when `du -sh target` shows over 20 GB and nobody builds: `cargo clean`.
