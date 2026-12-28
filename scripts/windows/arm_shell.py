"""Time Windows PowerShell, then run its two ARM64 tests in isolation."""
import os
from pathlib import Path
import re
import subprocess
import sys
import time


CASES = (
    "native::terminals::tests::powershell_accepts_another_command_after_a_login_command",
    "programs::tests::powershell_finds_installed_commands",
)


def measure():
    # pwsh itself uses a different runtime. Measure the inbox executable.
    shell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    started = time.monotonic()
    result = subprocess.run([shell, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command",
                             "$PSVersionTable.PSVersion.ToString()"], stdout=subprocess.PIPE, text=True)
    elapsed = (time.monotonic() - started) * 1000
    version = result.stdout.strip()
    print(f"Windows PowerShell {version} started and exited in {elapsed:.0f} ms")
    if result.returncode or not re.fullmatch(r"5\.1\.\d+(\.\d+)?", version):
        raise RuntimeError("Windows PowerShell 5.1 did not start correctly")


def test():
    # Keep the 15 s login and 30 s command lookup deadlines. A second
    # powershell.exe starting at the same time can exhaust them on ARM64.
    cargo = ["cargo", "test", "--locked", *os.environ["PKGS"].split(), "--bin", "herdr-app",
             "--config", 'profile.dev.package."*".opt-level=0',
             "--config", "profile.dev.package.herdr-shell.opt-level=0"]
    failed = []
    for name in CASES:
        print(f"Running {name}", flush=True)
        result = subprocess.run([*cargo, "--", "--color", "never", "--exact", name],
                                stdout=subprocess.PIPE, encoding="utf-8", errors="replace")
        print(result.stdout, flush=True)
        lines = result.stdout.splitlines()
        summaries = [line for line in lines if line.startswith("test result:")]
        if (result.returncode or f"test {name} ... ok" not in lines or len(summaries) != 1
                or not summaries[0].startswith("test result: ok. 1 passed; 0 failed;")):
            print(f"::error::{name} did not pass")
            failed.append(name)
    if failed:
        raise RuntimeError(f"Failed PowerShell tests: {failed}")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print("passed=" + " ".join(CASES), file=output)


if __name__ == "__main__":
    {"measure": measure, "test": test}[sys.argv[1]]()
