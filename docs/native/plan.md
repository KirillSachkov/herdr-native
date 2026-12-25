# Plan

- **Stage:** 1, Baseline. In progress.
- **Proven:** the untouched fork (`3178841`, 0.1.21 and 23 commits) builds and passes its tests, see the journal. `bench/compare.ts herdr-kit` starts Herdr with herdr-kit in a scratch home with stand-in agents and measures memory, processor time and start.
- **Next step:** measure herdr-kit 0.8.0 on a quiet machine; drivers for Orca, T3 Code and bb; the time of a frame while scrolling and streaming, and of a switch between threads.
- **After it:** `research/features.md` out of the capability tables, then the prototype of the feed.
- **Waits for the owner:**
  - The right `workflow` for the `gh` token (`gh auth refresh -h github.com -s workflow`): without it GitHub refuses every push that touches `.github/workflows`. The ready change of CI waits in the local branch `ci-fork`; until then Herdr's workflows stay as they are, and `release.yml` publishes nothing here, since its publishing jobs demand a tag pushed by Herdr's author.
  - Whether Actions are switched on for the fork (the tab Actions of the repository): no run has appeared after pushes to `master`.

## Journal

One line per finished step: date, result, commit.

- 25.12.2026. The untouched fork: `cargo +1.95.0 build --release --locked` with Zig 0.16.0 in 76 s. Tests on macOS: herdr-app 728 passed, 1 failed (`macos_check::…checker_job_waits_for_demand_and_runs_once`, passes alone on a quiet machine), 2 ignored; herdr-shell 746 passed, 1 failed (`tests::render::a_readonly_script_editor_remains_selectable` sends `ctrl-c`, upstream runs it on Linux only), 1 ignored; 10 in the smaller suites. Scripts: `bun run test:scripts`, 269 passed. Not run: `scripts/test-base` (Linux only), `tests/notices.rs`, `test_distribution.py`.
- 25.12.2026. `parity.md`: 1,374 behaviours of herdr-kit 0.8.0 in 32 areas. `research/orca.md`.
