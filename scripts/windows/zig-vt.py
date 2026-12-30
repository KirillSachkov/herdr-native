"""Select the installed ARM64 libraries for Zig 0.16's embedded Clang.

The VS 2026 image includes MSVC 14.44 alongside the default 14.52. The
newer STL requires Clang 22. Keep Ghostty's SIMD C++ code on a supported
toolset. The Rust compiler and the runner's default SDK are unchanged.
"""

import os
from pathlib import Path
import subprocess
import sys


def paths(studio, sdk):
    for tools in sorted(studio.glob("*/*/VC/Tools/MSVC/14.44.*"), reverse=True):
        if all((tools / file).is_file() for file in
               ("include/vcruntime.h", "include/yvals_core.h", "lib/arm64/vcruntime.lib")):
            break
    else:
        raise FileNotFoundError("MSVC 14.44 for ARM64 is required by Zig 0.16 on this image")

    for include in sorted((sdk / "Include").glob("10.0.*"), reverse=True):
        libs = sdk / "Lib" / include.name
        if all(file.is_file() for file in (
            include / "ucrt/stdlib.h", include / "um/windows.h", include / "shared/sdkddkver.h",
            libs / "ucrt/arm64/ucrt.lib", libs / "um/arm64/kernel32.lib",
        )):
            break
    else:
        raise FileNotFoundError("No complete Windows SDK for ARM64")
    return dict(include_dir=include / "ucrt",
                sys_include_dir=tools / "include",
                crt_dir=libs / "ucrt/arm64",
                msvc_lib_dir=tools / "lib/arm64",
                kernel32_lib_dir=libs / "um/arm64",
                gcc_dir="")


def configure(zig, target, studio, sdk):
    chosen = paths(studio, sdk)
    with target.open("x", encoding="utf-8", newline="\n") as out:
        for key, path in chosen.items():
            print(f"{key}={path}", file=out)
    # The x64 host has hung validating this file on the ARM64 runner.
    # Retry only a timeout, never a rejected toolset.
    command = [zig, "libc", target, "-target", "aarch64-windows-msvc"]
    try:
        subprocess.run(command, check=True, timeout=60)
    except subprocess.TimeoutExpired:
        print("::warning::Zig libc validation timed out after 60 s. Retrying once.", flush=True)
        subprocess.run(command, check=True, timeout=60)
    print("Zig ARM64 toolset", chosen["sys_include_dir"], chosen["kernel32_lib_dir"])


if __name__ == "__main__":
    configure(sys.argv[1], Path(sys.argv[2]),
              Path(os.environ["ProgramFiles"]) / "Microsoft Visual Studio",
              Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10")
