# Decisions

What the owner chose and why. A cancelled decision stays, with what replaced it beside it.

## By the owner

- **A fork of Herdr as a separate experiment** (25.12.2026). An agent had advised staying a mod, because of the cost of merging upstream and of shipping our own builds; the owner chose the fork to get an app that is wholly native.
- **The whole engine is rewritten, everything native, in Rust** (25.12.2026): very smooth, fast, light on memory.
- **Research comes first** (25.12.2026): Orca, T3 Code, bb and the best of today's environments; the best of each is taken.
- **It works well with all agents** (25.12.2026).
- **Everything herdr-kit does is carried over natively** (25.12.2026): full parity is the floor, not one source of ideas among others, and it comes before new capabilities. Only the owner drops one.
- **Everything is checked by tests, development is of the highest quality** (25.12.2026). What that means for a piece of work is in [brief.md](brief.md#quality).
- **Speed is not compared with other apps** (25.12.2026): the owner called it superfluous. Orca, T3 Code and bb are studied for what they do. Our own thresholds for speed and memory stay, so that a change that makes this app slower turns a check red.

## Chosen by agents

- **`--features bench` holds the hands and the stopwatch of the measurements** (25.12.2026, `src/drive.rs`): the window plays input into itself and answers with the time of every frame. The person's mouse stays theirs, and the ordinary build carries none of it.
- **The name `herdr-native` is a working one** (25.12.2026). The app gets its own before anything is given to other people.
- **The fork is public** (25.12.2026): GitHub makes a fork of a public repository public.
