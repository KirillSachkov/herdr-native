# Plan

- **Stage:** 5, Parity with herdr-kit. Stages 1–4 are closed.
- **Proven:** the untouched fork builds and passes its tests; Herdr with herdr-kit is measured; thirteen apps are read and merged into `research/features.md`; the feed holds 5,000 turns at 2.3 ms a frame or less; [architecture.md](architecture.md) is written, with budgets.
- **Working since stage 4:** the conversation (`crates/talk`), the bridges of Claude Code and Codex (`crates/agents`), the engine with its hosts and journal (`crates/engine`). With stand-ins of both agents: an answer word by word, steps, leave, questions, stop, queue, a message into the turn, background commands; the engine is killed four times within one answer and nothing is lost or said twice. `scripts/check-native` proves it. Both real agents have gone the same way once: `cargo test -p engine --test whole real -- --ignored --nocapture`, on the person's plan, so only when a bridge or an agent has changed.
- **The native window** is the program `herdr-native` in `crates/desk`: the list, the feed, the field with queue, files, tasks and menus, what an agent asks. To run it apart from everything: `cargo build -p engine --bins && HERDR_NATIVE_HOME=<scratch folder> cargo run -p desk`.
- **Parity:** of 1,392 rows 75 are `done` and 110 `doing`; every row of the two names its test.
- **Next step:** first finish the rows marked `doing`: what each still lacks is in its own text. Then the sections in the order of [features.md](research/features.md), beginning with what daily work rests on: the rest of the list and the field (`TH`, `CO`), the feed (`CF`), search and past sessions (`SE`), files and changes (`FI`, `CG`), terminals (`TE`).
- **Known gaps of the slice:** when the engine comes back the feed is laid out anew, so the place of scrolling and what was unfolded are lost; the model button says “Model” until an agent has once told its models; started from the Dock the app would not know the PATH of the login shell; the window gives nothing to a screen reader.
- **CI:** `native.yml` runs `scripts/check-native` on macOS and Linux, Herdr's `ci.yml` the app this fork grew from; `release.yml` is gone. The git login of this Mac has no right to touch `.github/workflows`, the one of `gh` has: such a push goes by `git -c credential.helper= -c credential.helper='!gh auth git-credential' push origin master`.
- **Waits for the owner:**
  - The rows marked `ask` in `research/features.md`. What the agent advises, and does until told otherwise:
    - Commits, push, pull requests: stay out, as decided on 23.12.2026. The exception worth having is the state of the pull request and its checks on the thread, read only.
    - A browser inside the app, HTML and MCP apps in a reply: stay out, as decided on 24.12.2026.
    - Archive, snooze, threads that leave by a timer: stay out, a thread stays until it is closed.
    - Several accounts of one agent; dictation; push to the phone; compaction by itself: later, each on the owner's word.
    - Plugins: JavaScript mods go together with the old window; a program can work with the engine over its socket, as `kit` does. Panels by other people: later, on the owner's word.
  - Twelve places where herdr-kit's documents and code disagree: [Open questions](parity.md#open-questions). The safer reading is taken meanwhile.

## Journal

One line per finished step: date, result, commit.

- 25.12.2026. The untouched fork: `cargo +1.95.0 build --release --locked` with Zig 0.16.0 in 76 s. Tests on macOS: herdr-app 728 passed, 1 failed (`macos_check::…checker_job_waits_for_demand_and_runs_once`, passes alone on a quiet machine), 2 ignored; herdr-shell 746 passed, 1 failed (`tests::render::a_readonly_script_editor_remains_selectable` sends `ctrl-c`, upstream runs it on Linux only), 1 ignored; 10 in the smaller suites. Scripts: `bun run test:scripts`, 269 passed. Not run: `scripts/test-base` (Linux only), `tests/notices.rs`, `test_distribution.py`.
- 25.12.2026. `parity.md`: 1,374 behaviours of herdr-kit 0.8.0 in 32 areas. `research/orca.md`.
- 25.12.2026. `research/t3code.md`, `research/bb.md`. After the bench feature: herdr-app 730 tests passed, 2 ignored; the smaller suites 8 passed, 3 ignored. After a change of `Cargo.toml` run `scripts/notices.ts`: it wants Bun and `cargo-about` 0.9.3.
- 25.12.2026. Stage 1 closed. Herdr 0.1.21 with herdr-kit 0.8.0, `HERDR_KIT=<clone> bun bench/measure.ts` (MacBook Pro, 12 cores, 24 GB; 200 past sessions, a talk of 4,000 items; window 1280×820 on the screen; the machine was busy, load 18–38, so times are an upper bound):

  | Figure | Value |
  | --- | --- |
  | Memory of the app, its core and the engine | 219 MB with five past threads, 222 MB with ten live ones, 224 MB with three agents talking |
  | Processor at rest, 100 is one core | 3–4 %, about 220 wakeups a second |
  | Processor with three agents talking | 7.5 % |
  | Start, until the window is on the screen | 519 ms, the middle of five |
  | Main thread per frame while the long talk scrolls, 5,000 px/s | half 4.6 ms, 95 of 100 12.9 ms, worst 26.3 ms; 3 frames of 115 late |

  Not measured: frames of a streaming answer and of a switch between threads. The script has both, but in its last run the window was covered and macOS drew nothing; it now refuses such a run.
- 25.12.2026. `research/landscape.md` and ten pages: Zed, OpenCode, Ghostex, the Codex app, Claude Code desktop, Grok Build, Conductor, Paradev, Paseo, Warp.
- 25.12.2026. Stage 2 closed: `research/features.md`, 162 rows out of the thirteen pages.
- 25.12.2026. Stage 3 closed: `crates/feed` with `cargo run --release -p feed --example cost -- --check`, `architecture.md`. herdr-kit has no commits after `d7665ce`.
- 26.12.2026. Claude Code 2.1.358 and Codex 0.180.0 through the engine: an answer that outlives a crash of the engine, leave for a command, the program ended when idle and the conversation resumed, stop, queue, a question. No message that the bridges do not know and should. `scripts/check-native --cost`, release build: a host 1.5 MB, 1.6 MB after an answer of 20,000 words; the engine 1.5 MB empty, 6.0 MB with a talk of 5,000 turns open; the engine gives such a talk to a view in 0.5 ms.
- 26.12.2026. The feed on the items of `talk`: turns fold to their answer, steps in groups, code, errors, notes, the working line, both themes, English and Russian. 24 tests, one of them with 400 invented histories, where a feed that heard changes equals one laid out anew. All frames within 3 ms, a chat opens with its window in 11 ms.
- 26.12.2026. The native window over the engine. 13 tests of it with keys and presses, two of them with the real engine: the window closes and the engine crashes within one answer, both come back, the answer is whole and said once, the draft is there. Pictures of every state in both themes and languages: `cargo run -p desk --example shots -- <folder> [--dark] [--ru]`.
- 26.12.2026. The living window measured, `bun bench/native.ts --front --check`: 160 ms to the window, 178–201 MB of which 101 are the system's own, 341 million instructions a second with three agents writing. On the way there: 119 frames a second became 33, the spinner turns at 20, grown text is parsed in its own frame (patch B32; all 1,855 tests of `gpui-base` pass).
- 26.12.2026. Stage 4 closed. The window with a mouse and keys on the screen, light in English and dark in Russian, with stand-ins: new thread, queue, leave, question, menus, draft over a restart, the window closed within an answer, stop. Found and mended: after a press on a card the keyboard did not come back to the field. Then once with Claude Code (Haiku 5.5) and Codex (6.3-Astra) in an empty folder: leave for a command, a long answer that grew while the window was closed, a queue, a stop; a question of Claude's outlived a restart of the window. herdr-kit has no commits after `d7665ce`.
- 26.12.2026. Stage 5, the list of threads: pins above the others, names of the person's own, “unread”, a closed thread keeps its conversation and comes back by ⌘⇧T or by a message, the keys of both systems in one table, a held closing key closes once. Checked with a mouse in both themes. Found by a test: a thread closed before its conversation had come stayed empty when it was opened again.
- 26.12.2026. CI of the fork: `release.yml` gone, `native.yml` added. Titles: the name Claude Code gives a conversation is read from its record after a turn, and once when the engine starts; first words come without marks of pictures and addresses; a message without words is “Picture” or “Files”. Not yet seen with a mouse.
- 26.12.2026. The field: a list of the agent's commands and skills on `/` (`$` with Codex) and of files on `@`, ↑ and ↓ through what was said, a paste of 20,000 letters as a file. The engine asks an agent for the commands of a folder apart from any conversation and finds files by letters. The first run of CI on Linux: clippy clean, five tests of the window pressed the keys of a Mac; they now press those of their system. Not yet seen with a mouse. With the real agents, no message sent: Claude Code told 81 commands in 1.3 s, Codex 23 in 0.4 s, and no session was left behind (`commands_of_a_folder` in `real.rs`).
- 26.12.2026. herdr-kit 0.9.0 (`94db458`): 17 new rows in `parity.md`, seven of the limits and ten of the mobile chat, one changed. The limits: the line under the list, its menu with every limit, the tokens of the week and the refresh after a reset. The engine asks both agents beside each other, 1.4 s with the real ones; a week of records, 6.1 GB in 1,949 files, is counted in 1.9 s with four threads on a busy machine (`cargo test --release -p engine --test whole plans_and_tokens -- --ignored --nocapture`). Not yet seen with a mouse.
