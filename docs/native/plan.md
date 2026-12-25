# Plan

- **Stage:** 1, Baseline. In progress.
- **Proven:** the fork is cloned at upstream `3178841` (0.1.21 and 23 commits), the submodule `vendor/ghostty` is in place.
- **Next step:** build the untouched fork, run its tests, write the measuring scenario.
- **After it:** CI of the fork, stage 2 with `parity.md` as its first page.
- **Waits for the owner:**
  - The right `workflow` for the `gh` token (`gh auth refresh -h github.com -s workflow`): without it GitHub refuses every push that touches `.github/workflows`. The ready change of CI waits in the local branch `ci-fork`; until then Herdr's workflows stay as they are, and `release.yml` publishes nothing here, since its publishing jobs demand a tag pushed by Herdr's author.
  - Whether Actions are switched on for the fork (the tab Actions of the repository): no run has appeared after pushes to `master`.

## Journal

One line per finished step: date, result, commit.
