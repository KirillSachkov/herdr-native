# Plan

- **Stage:** 2, Research.
- **Proven:** the untouched fork builds and passes its tests; Herdr with herdr-kit is measured, see the journal.
- **Next step:** `research/features.md`: one row for each capability out of the tables of the pages in `research/`, with who does it best, whether we take it and the priority.
- **After it:** the prototype of the feed: a talk of thousands of turns that scrolls while it streams, one row of the list for one block of Markdown.
- **Waits for the owner:**
  - The right `workflow` for the `gh` token (`gh auth refresh -h github.com -s workflow`): without it GitHub refuses every push that touches `.github/workflows`. The ready change of CI waits in the local branch `ci-fork`; until then Herdr's workflows stay as they are, and `release.yml` publishes nothing here, since its publishing jobs demand a tag pushed by Herdr's author.
  - Whether Actions are switched on for the fork (the tab Actions of the repository): no run has appeared after pushes to `master`.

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
