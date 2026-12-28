"""Verify the hosted ARM64 checks without starting a shell or running Cargo."""
from contextlib import redirect_stdout
from io import StringIO
import os
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import arm_shell

LOGIN = "native::terminals::tests::powershell_accepts_another_command_after_a_login_command"
LOOKUP = "programs::tests::powershell_finds_installed_commands"


def passed(name):
    return f"test {name} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n"


class ArmShell(unittest.TestCase):
    def test_only_the_inbox_shell_running_51_counts(self):
        for version, status in [("5.1.1.2", 0), ("7.5.4", 0), ("5.1.1", 1)]:
            with self.subTest(version=version, status=status), redirect_stdout(StringIO()), \
                    patch.dict(os.environ, SystemRoot="Shop"), \
                    patch("subprocess.run", return_value=CompletedProcess([], status, version)) as run:
                if version == "5.1.1.2":
                    arm_shell.measure()
                else:
                    with self.assertRaises(RuntimeError):
                        arm_shell.measure()
                command = run.call_args.args[0]
                self.assertEqual(Path(command[0]), Path("Shop/System32/WindowsPowerShell/v1.0/powershell.exe"))
                self.assertIn("-NoProfile", command)
                self.assertIn("-NonInteractive", command)

    def test_only_two_isolated_successes_may_publish_skips(self):
        packages = "-p herdr-app --features herdr-app/native"
        for case, login, lookup, ok in [
            ("both", (0, passed(LOGIN)), (0, passed(LOOKUP)), True),
            ("missing", (0, "test result: ok. 0 passed;"), (0, passed(LOOKUP)), False),
            ("failed", (0, passed(LOGIN)), (1, passed(LOOKUP)), False),
            ("wrong name", (0, passed(LOGIN)), (0, passed(LOGIN)), False),
            ("extra", (0, passed(LOGIN).replace("1 passed", "2 passed")), (0, passed(LOOKUP)), False),
        ]:
            replies = [CompletedProcess([], *result) for result in (login, lookup)]
            with self.subTest(case=case), TemporaryDirectory() as root, redirect_stdout(StringIO()), \
                    patch.dict(os.environ, PKGS=packages, GITHUB_OUTPUT=str(Path(root) / "output")), \
                    patch("subprocess.run", side_effect=replies) as run:
                output = Path(root) / "output"
                output.touch()
                if ok:
                    arm_shell.test()
                    self.assertEqual(output.read_text(), f"passed={LOGIN} {LOOKUP}\n")
                else:
                    with self.assertRaises(RuntimeError):
                        arm_shell.test()
                    self.assertEqual(output.read_text(), "")
                self.assertEqual(run.call_count, 2)
                for command, name in zip(run.call_args_list, (LOGIN, LOOKUP)):
                    args = command.args[0]
                    self.assertEqual(args[:9], ["cargo", "test", "--locked", *packages.split(), "--bin", "herdr-app"])
                    self.assertEqual(args[-5:], ["--", "--color", "never", "--exact", name])


if __name__ == "__main__":
    unittest.main()
