# Testing strategy

Write a failing behaviour test first for a new feature or a fix, see it fail for the expected reason, then implement. The tests of herdr-kit are a ready description of behaviour: port them.

These seams are agreed; ask the owner only about a new kind of seam:

- **The pure crates** `talk`, `agents`, `phrases`: tables of lines and results beside the code. `cargo test --locked -p talk <name>`.
- **The programs**: `crates/engine/tests/whole` runs the engine, the hosts and the stand-in agents as separate programs and ends them at bad moments. The words of a message choose what a stand-in does, see `turn` in `crates/engine/examples/stand-in.rs`; a new protocol case gets its word there.
- **The window without a screen**: `crates/desk/tests/window` and `crates/feed/tests/window`, with keys and presses, in the light theme and with `HERDR_TEST_DARK=1` in the dark one. `scripts/drawing-changed` says when the dark one is needed outside Linux.
- **The window inside Herdr**: `native::tests` and the modules of `src/native/`, in the binary `herdr-app` with `--features native`.
- **Pages, files, updates**: the tests of `web`, `papers` and `refresh`.
- **A budget**: a case of the examples `cost` and `frames` or of the tests `weight`, with a threshold that turns red.
- **A real program or system** (shell and core, SSH, phone, package, Windows): the `scripts/test-native-*`. Most open with a line that says what they need.
- **Drawing** is looked at by [verify.md](verify.md), the state before the change included.

Before an engine test of one crate build what it starts: `cargo build --locked -p engine --bins --examples`. A stale stand-in fails the test for the wrong reason.

One test covers one risk. Which tests are worth keeping, removing one, flaky ones: [tests.md](../../.agents/skills/pipeline/tests.md) of the `pipeline` skill. A script that a test runs is written by another process, as `script` in `crates/engine/tests/whole/rig.rs` does: a program that a parallel test is starting would keep our own handle open, and Linux answers “Text file busy”. While building run what the change touches; the checks of [the settings](project-settings.md) once at the end. The name of the test goes into its row of [parity.md](../native/parity.md).

Tests may use invented sessions, homes and projects only: never the owner's profile, a signed-in agent or the network. The ignored tests `real` talk to the real agents on the owner's plan: ask before each run.
