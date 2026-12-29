"""Exercise the hosted runner with disposable command fixtures and no Xcode."""

from contextlib import ExitStack, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import runpy
import subprocess as sp
import sys
import tempfile
import time
import unittest
from unittest.mock import Mock, patch

scripts = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(scripts))
runner = runpy.run_path(str(scripts / "test-native-phone-ios"))


class HostedRunner(unittest.TestCase):
    runtime = "com.apple.CoreSimulator.SimRuntime.iOS-26-0"
    model = "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro"
    udid = "A327CEB3-B051-47DD-BF5B-E44962E3D36C"

    def setUp(self):
        self.commands = []
        self.devices = []
        self.created = None
        self.failures = set()
        self.worker = Mock(pid=9050)
        self.worker.wait.return_value = 0
        self.log = StringIO()
        fixtures = ExitStack()
        self.addCleanup(fixtures.close)
        fixtures.enter_context(redirect_stdout(self.log))
        fixtures.enter_context(patch("subprocess.run", side_effect=self.run_command))
        fixtures.enter_context(patch("subprocess.Popen", side_effect=self.run_command))
        fixtures.enter_context(patch("os.killpg", side_effect=self.terminate))

    def terminate(self, group, _signal):
        self.assertTrue(self.isolated)
        self.assertEqual(group, self.worker.pid)
        self.commands.append("terminate")

    def run_command(self, cmd, **kwargs):
        if cmd[0] == "xcodebuild":
            self.commands.append(cmd[1])
            self.assertIn("platform=iOS Simulator,id=" + self.udid, cmd)
            if cmd[1] in self.failures:
                self.worker.wait.side_effect = [sp.TimeoutExpired(cmd, 150), 1]
            self.isolated = kwargs.get("start_new_session", False)
            return self.worker
        self.assertEqual(cmd[:2], ["xcrun", "simctl"])
        operation = cmd[2]
        self.commands.append(operation)
        if operation in self.failures:
            raise sp.CalledProcessError(1, cmd)
        result = ""
        if cmd[2:4] == ["list", "devices"]:
            result = json.dumps(dict(devices={self.runtime: self.devices}))
        elif operation == "list":
            result = json.dumps(dict(runtimes=[dict(
                name="iOS 26.0", version="26.0", identifier=self.runtime, isAvailable=True,
                supportedDeviceTypes=[dict(identifier=self.model)])]))
        elif operation == "create":
            if self.created is not None:
                self.devices.extend(dict(name=cmd[3], deviceTypeIdentifier=model, udid=udid)
                                    for model, udid in self.created)
                raise sp.TimeoutExpired(cmd, kwargs["timeout"])
            result = self.udid
        else:
            self.assertEqual(cmd[3], self.udid)
        return sp.CompletedProcess(cmd, 0, stdout=result)

    def test_build_before_boot_and_leave_safari_to_xctest(self):
        checks = runner["Checkpoints"](None)
        checks.progress.update("safari clicked dark light portrait app-clicked app-dark app-light landscape offline".split())
        with tempfile.TemporaryDirectory() as root, runner["simulator"]() as udid:
            runner["exercise"](udid, "http://localhost:10240", Path(root) / "Phone", checks, time.monotonic() + 640)
        self.assertNotIn("openurl", self.commands)
        self.assertLess(self.commands.index("build-for-testing"), self.commands.index("bootstatus"))
        self.assertLess(self.commands.index("bootstatus"), self.commands.index("test-without-building"))
        self.assertEqual(self.commands[-2:], ["shutdown", "delete"])

    def test_a_stalled_build_ends_its_own_process_group_before_device_cleanup(self):
        self.failures.add("build-for-testing")
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(sp.TimeoutExpired), runner["simulator"]() as udid:
                runner["exercise"](udid, "http://localhost:10240", Path(root) / "Phone",
                                   runner["Checkpoints"](None), time.monotonic() + 640)
        self.assertEqual(self.commands[-3:], ["terminate", "shutdown", "delete"])
        self.assertIn("build-for-testing", self.log.getvalue())

    def test_device_created_before_simctl_timed_out_is_removed(self):
        self.created = [(self.model, self.udid)]
        with self.assertRaises(sp.TimeoutExpired), runner["simulator"]():
            self.fail("the timed out command must stop the run")
        self.assertIn("delete", self.commands)

    def test_creation_recovery_never_deletes_ambiguous_or_preexisting_devices(self):
        other = "8C68FDE2-2D1B-49C5-8F05-1ACC84908E4F"
        for devices in ([(self.model, self.udid), ("other", other)],
                        [(self.model, other)], [("other", self.udid)], []):
            with self.subTest(devices=devices):
                self.devices = [dict(name="already here", deviceTypeIdentifier=self.model, udid=other)]
                self.created = devices
                self.commands.clear()
                with self.assertRaises(sp.TimeoutExpired), runner["simulator"]():
                    self.fail("unexpected simulator")
                self.assertNotIn("delete", self.commands)
                self.assertNotIn("shutdown", self.commands)

    def test_teardown_reports_errors_without_masking_the_primary_failure(self):
        self.failures = {"shutdown", "delete"}
        with self.assertRaisesRegex(RuntimeError, "test failed"), runner["simulator"]():
            raise RuntimeError("test failed")
        for action in ("shutdown", "delete"):
            self.assertIn(action, self.log.getvalue())
        with self.assertRaises(sp.CalledProcessError), runner["simulator"]():
            pass
        self.created = [(self.model, self.udid)]
        with self.assertRaises(sp.TimeoutExpired), runner["simulator"]():
            self.fail("unexpected simulator")


if __name__ == "__main__":
    unittest.main()
