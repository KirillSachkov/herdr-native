# Verify here

Facts for `verify-app`. Use the checkout and the `target/` the caller names, with `RUSTUP_TOOLCHAIN=1.95.0` and Zig as in [the settings](project-settings.md#checks). Agents are stand-ins, homes are private, and the owner's Herdr is never touched.

## Start

Take the first way that can show the item:

| Way | Shows | Command |
| --- | --- | --- |
| Pictures without a screen | A state of the window, a look, words | `agent-heavy -- cargo build --locked -p engine --bins --examples`, then `cargo run --locked -p desk --example shots -- "$PWD/.evidence/shots" [--dark] [--ru]`. Other sets: `--list`, `--beside`, `--files`, `--worktrees`, `--transfer`, `--feed-menu`, `--jobs` |
| A window in a container | Mouse, keys, scrolling, 1,000 threads | `scripts/test-native-window`, [below](#the-window-in-a-container) |
| The demo app on the Mac | Everything together: WebKit pages, terminals, menus, panels | [Below](#the-demo-app). It opens on the owner's screen |

No window shows the revision: the proof is `git rev-parse HEAD` with an empty `git status --short` before the build.

### The window in a container

Needs Docker and Linux binaries of this revision, built in Linux; without them take another way. The build there: `cargo build --locked --release -p desk -p engine --bins --examples`. Another folder than `target/release` goes into `--bin`. The container has no network and removes itself.

```sh
mkdir -p .evidence
cat > .evidence/steps.json <<'END'
[["shot", "before"], ["key", "ctrl+k"], ["type", "receipt"], ["wait", 300], ["shot", "after"]]
END
agent-heavy -- scripts/test-native-window --name <task> --steps .evidence/steps.json
```

Steps: `move x y`, `click x y`, `wheel 4|5 n`, `key`, `type`, `wait ms`, `shot name`, on a screen of 1440 × 900. Pictures of both themes are in `target/bench/<task>`: copy them to `.evidence/` and delete that folder.

### The demo app

```sh
app=$(agent-heavy -- scripts/preview-native | tail -1); root=${app%/*}
HERDR_NATIVE_BACKGROUND=1 "$app/Contents/MacOS/herdr-native-demo" >"$root/window.log" 2>&1 &
```

`HERDR_NATIVE_BACKGROUND=1` leaves the owner's window in front. On a Mac a window that is wholly covered stops redrawing: keep a part of it visible while you take pictures. To stop, end the window, then its engine, which goes on without it, then the core of this run:

```sh
: "${app:?}" "${root:?}"
kill $(pgrep -f "$app/Contents/MacOS/window")
HERDR_NATIVE_HOME="$root/engine" "$app/Contents/MacOS/herdr-native-engine" stop
env HOME="$root/home" XDG_CONFIG_HOME="$root/home/.config" XDG_STATE_HOME="$root/state" \
  HC_SESSION="native-${root##*.}" hc server stop
rm -rf "$root"
```

Set `app` and `root` again in every new shell, and see that `root` begins with `/tmp/hn-demo.` before you stop anything: without `HC_SESSION` the last command but one would reach the owner's core.

## Drive

- **A person** writes in the field and presses. The words of a message choose what a stand-in does: `ask` wants a permission, `question` puts a question, `steps` works in three steps, `shell` leaves a command running, `limit` ends on the plan limit, `crash` dies. All of them are in `turn` of `crates/engine/examples/stand-in.rs`.
- **An agent** uses `kit`: `HERDR_NATIVE_HOME="$root/engine" "$app/Contents/MacOS/herdr-native-engine" kit <command>`. `kit` on the `PATH` is the owner's.

| The item needs | How to get it |
| --- | --- |
| Many threads, a talk of 4,000 items | `target/release/examples/seed <new folder>`; the window in a container has it already |
| The engine lost in the middle of an answer | End the engine's process of this run by its id, then look at the same thread |
| The person's look, theme and keys | `scripts/preview-native --import <a copy of a profile>` |
| Update and rollback | `agent-heavy -- scripts/test-native-updates` |
| The phone | `scripts/test-native-phone --help`, and [the interactive check](../native/architecture.md#phone-access) |

## Look also at

- Both themes and both languages of every changed view. A row of [parity.md](../native/parity.md) closes only after a check with a mouse in both themes.
- 1180 × 780, the usual window, and 560 × 420, the small one, where the list still shows. In place of the widths of a web page.
- Content zoom of 300 % when the layout changed.

## Cannot be shown here

- Signing in to a provider, limits and answers of a real model: stand-ins speak their protocols.
- Windows, WSL and Mac on Intel: the jobs of [CI](project-settings.md#ci), the Mac by hand. A physical phone, VoiceOver and NVDA: nobody has checked them yet.
- A signed download and its attestation: nothing is published.
