# Herdr Native installation and updates

This is the separate desktop application. It runs without a previous copy of Herdr. The ordinary Herdr profile and its mod are outside this procedure. Terminals use Herdr Core (`hc`) on the user's PATH.

## Before acting for someone

1. Use the release channel unless the owner chose another channel or a version. Check the system and CPU with `uname -s` and `uname -m`. The Unix package targets are macOS and Linux on x86-64 and ARM64. Windows x64 and ARM64 have separate package names and a PowerShell bootstrap. They still need a signed release and a real installation check.
2. Check for `curl`, GitHub CLI (`gh`) with attestation verification, and either `shasum` or `sha256sum`. Check the release contains both the launcher and ZIP for this target. Source builds and disposable trials have no update channel. A local package test does not constitute a release.
3. Tell the owner which version, source, paths and data the operation affects. For removal say explicitly whether it keeps the journal. **Wait for the owner's yes** before installing, updating or removing. Permission to try a temporary build covers only that build. Permission to install does not cover publication or a forced change to a working agent.
4. Run only the chosen operation. If agents are busy, report the list and wait or schedule the update. Never add `--now` without the owner's explicit permission for that operation.
5. Check the result below. Tell the person what ran, what is still pending and any failure.

## Install from a published, verified release

From a trusted checkout, run `sh scripts/install-native`. The same command updates a previous installation. Add `--version 1.2.3` for a specific release. This example number illustrates the syntax. The command needs a published package, its GitHub SHA-256 digest and a signed provenance attestation from this project's release workflow for that tag. Stop if any check fails. Do not substitute Herdr's installer or open an unverified download.

The launcher is `~/.local/bin/herdr-native`. On macOS a link at `~/Applications/Herdr Native.app` opens the same program. Versions live in `~/.local/share/herdr-native/versions`. The sibling `data` folder holds the separate engine, profile and panel state. No existing Herdr installation needs to be opened first.

Run `~/.local/bin/herdr-native status` and check the version. Open the window and check its thread list. Use the arrow beside Settings for channels, notes and history. After a successful update, reopen the window to load the new interface.

## Update an installed copy

Run `herdr-native check` to see the offer and `herdr-native fetch` to download it. In the window, confirm the build once more before installing, scheduling or rolling back. In a terminal, `herdr-native update` uses the last offer. A compatible engine can rejoin the current turn. For an incompatible engine, wait for the agents to finish, close the windows and repeat. `herdr-native update --when-idle` queues the selected build for a later check in an open window. Use `herdr-native cancel` to cancel it.

A package on disk can be selected with `herdr-native install --version 1.2.3 --file /path/to/package.zip`. It must have the same digest and provenance as the published package. Report missing releases, connectivity and verification errors. Do not change the source or turn checks off to get past one.

Use `herdr-native rollback` to exchange the installed program for the last retained version. The current journal, shortcuts and window layout stay. Check the version and the last action in the update window.

## Remove

Close all windows and wait for agents to finish. Run `herdr-native remove` to remove the program and its launcher links and keep the data for a later installation. Only if the owner expressly asked to erase the data too, use `herdr-native remove --all`. A full removal still waits for active agents. This operation never deletes provider session folders.

Check that the launcher and application links are gone. Verify the journal still exists after ordinary removal and the Native installation directory is gone after full removal.

## Windows

The packager reads the [PE machine type](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format#machine-types) of the launcher, engine and window. All three must agree. This also handles a packaging interpreter running under x64 emulation on an ARM64 system.

On the Windows 11 ARM64 runner the Rust compiler, LLVM and app target are ARM64. The terminal build uses the x64 host executable from the [official Zig 0.16.0 archive](https://ziglang.org/download/index.json), pinned by SHA-256. Cargo still requests `aarch64-windows-msvc` for the static terminal library. The [Windows image](https://github.com/actions/runner-images/blob/win11-vs2026-arm64/20261213.244/images/windows/Windows11-VS2026-Arm64-Readme.md) includes two versions of the C++ standard library. The default 14.52 headers require Clang 22. [The Zig setup](../../scripts/windows/zig-vt.py) selects the installed 14.44 headers and ARM64 libraries through `ZIG_LIBC`. This keeps SIMD enabled and leaves the Rust compiler and Visual Studio defaults alone.

From a trusted checkout on Windows, the corresponding installer is `./scripts/install-native.ps1`. Its optional argument is `-Version 1.2.3`. It checks the launcher with GitHub CLI and the release digest. PowerShell, `curl.exe` and `gh.exe` are required. No administrator account or policy change is requested. Only use the published launcher for the system and CPU in question. The test scripts use stand-ins.

The entry point is `~/.local/bin/herdr-native.ps1`. Pass the same commands as on Unix. An update or rollback selects a new version by digest, so a process can finish using the previous version. Use the PowerShell entry point for removal. A launcher executing inside the installed version refuses to delete itself.

### Agents in WSL

Install the separate Windows application first. With an empty profile and a stopped engine, run `~/.local/bin/herdr-native.ps1 wsl "Shop"` in Windows, replacing Shop with the distribution name. From that Linux distribution run `sh scripts/connect-native-wsl` to check the binding. The script locates the Windows user's launcher and calls `wsl --check`. The equivalent check from Windows is `~/.local/bin/herdr-native.ps1 wsl --check "Shop"`.

The desktop, journal and Core stay in Windows. Agents and project shells run in the selected Linux distribution. Selecting a different distribution or returning to native Windows with `wsl --windows` requires an empty profile and a stopped engine. A conflicting `wsl` setting in the Windows profile stops the change. Keep existing projects and history in their original profile.

The hosted Windows test uses the [WSL1 feature of the Windows Server runner](https://github.com/actions/runner-images/blob/main/images/windows/Windows2022-Readme.md#windows-features). On a new runner without registrations, `scripts/test-native-wsl` imports a checked [Alpine 3.23.8 root filesystem](https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/x86_64/) under a new name. It tests the installed entry point, file list, bitmap and agent, then changes the [drive mount root](https://learn.microsoft.com/en-us/windows/wsl/wsl-config#automount-settings) inside that guest alone. Removing the guest requires a matching name and installation directory. The script refuses local runs.

## Rehearsal

`agent-heavy -- scripts/test-native-updates` builds two temporary packages, uses local stand-ins for the network, GitHub CLI and the agent, and exercises the real launcher, engine and journal. It does not publish or install into the user's home. Use `scripts/package-native` only with a fresh output directory for local package tests.

With `hc` on the path on Unix, run `agent-heavy -- scripts/test-native-updates --core`. For each check a temporary program in the test package’s window slot reports the Core session chosen by the launcher. The original executable returns to its slot before the next package operation. The test shell must keep its PID, its unexported variable and its ability to write a new result in the project through the update and the rollback. The test stops that private server on exit.
