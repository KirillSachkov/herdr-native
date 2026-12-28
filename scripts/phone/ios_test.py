"""Offline checks for the iOS observer protocol. Uses no device, server or companion."""

import unittest
from unittest.mock import patch

from ios import Checkpoints


class Observer(unittest.TestCase):
    def setUp(self):
        self.switches = []
        self.checks = Checkpoints(self.switches.append)
        self.clock = patch("time.monotonic", return_value=1).start()
        patch("builtins.print").start()
        self.addCleanup(patch.stopall)

    def send(self, standalone=True, dark=False, wide=False, **changes):
        state = dict(standalone=standalone, installed=True, controlled=True, reduced=True, still=True,
                     visible=True, padded=True, noSpinner=True, clicked=True, gallery=wide,
                     dark=dark, theme="graphite" if dark else "paper", scheme="dark" if dark else "light",
                     chrome="#101114" if dark else "#efefed", offline=False, refreshed=False, wide=wide,
                     insets=[0, 62, 21, 62] if wide else [62, 0, 34, 0])
        state["meta"] = state["chrome"]
        state["tap"] = {"name": "settings"} if changes.get("clicked") is False else None
        return self.checks.update({**state, **changes})

    def themes(self, standalone):
        self.send(standalone, clicked=False)
        self.send(standalone)
        self.send(standalone, dark=True)
        self.send(standalone)

    def test_installed_app_requires_its_own_taps_and_both_system_changes(self):
        self.themes(False)
        self.send(clicked=False)
        self.send(wide=True)
        self.assertNotIn("landscape", self.checks.progress)
        self.send()
        self.assertEqual(self.switches, ["dark", "light", "dark"])
        self.send(standalone=False, dark=True)
        self.send(dark=True, theme="paper")
        self.assertNotIn("app-dark", self.checks.progress)
        self.send(dark=True)
        self.assertEqual(self.switches, ["dark", "light", "dark", "light"])
        self.send(meta="stale")
        self.assertNotIn("app-light", self.checks.progress)
        self.send()
        self.assertTrue({"app-clicked", "app-dark", "app-light"} <= self.checks.progress)

    def test_system_theme_changes_and_restores_the_installed_palette(self):
        self.themes(False)
        self.send(clicked=False)
        self.send()
        self.send(dark=True, chrome="#efefed", meta="#efefed")
        self.assertNotIn("app-dark", self.checks.progress)
        self.send(dark=True)
        self.send(chrome="#101114", meta="#101114")
        self.assertNotIn("app-light", self.checks.progress)
        self.send()
        self.assertIn("app-light", self.checks.progress)

    def test_only_the_controlled_standalone_page_can_request_taps(self):
        target = dict(name="settings", x=352, y=94, width=402, height=874)
        self.send(clicked=False, tap=target)
        self.assertNotIn("portrait", self.checks.progress)
        self.themes(False)
        self.send(controlled=False, clicked=False, tap=target)
        self.assertIsNone(self.checks.status()["tap"])
        self.send(clicked=False, tap=target)
        self.assertEqual(self.checks.status()["tap"], target)
        self.send(clicked=False, visible=False)
        self.assertIsNone(self.checks.status()["tap"])
        self.send(clicked=False, tap={**target, "name": "auto"})
        self.assertEqual(self.checks.status()["tap"]["name"], "auto")
        self.send()
        self.assertIsNone(self.checks.status()["tap"])

    def test_a_failed_system_command_is_not_a_lost_poll(self):
        def fail(mode):
            raise OSError("no device")

        self.checks.appearance = fail
        self.send(standalone=False)
        self.send(standalone=False, dark=True)
        self.assertIn("no device", self.checks.status()["failure"])
        self.assertNotIn("dark", self.checks.progress)

    def test_two_seconds_includes_switch_and_repeated_observations(self):
        self.themes(False)
        self.send(clicked=False)

        def switch(mode):
            self.clock.return_value += 1.75

        self.checks.appearance = switch
        self.send()
        self.clock.return_value += 0.25
        self.send(dark=True)
        self.assertIn("app-dark", self.checks.progress)
        self.clock.return_value += 0.2
        self.send(dark=True)
        self.clock.return_value += 0.1
        self.send()
        self.send()
        self.assertNotIn("app-light", self.checks.progress)
        self.assertIn("app-light", self.checks.failure)

    def test_dropped_commands_are_reissued_until_a_new_document_acknowledges(self):
        self.themes(False)
        for _ in range(2):
            self.assertEqual(self.send(controlled=False, clicked=False), "refresh")
        self.assertEqual(self.send(controlled=False, refreshed=True, clicked=False), "")
        self.themes(True)
        self.send(wide=True)
        for _ in range(2):
            self.assertEqual(self.send(), "offline")
        self.assertTrue(self.checks.stopped)
        self.assertEqual(self.send(offline=True), "")
        self.assertNotIn("offline", self.checks.progress)
        self.checks.denied.update({"/", "/style.css", "/app.js"})
        self.assertEqual(self.send(offline=True, controlled=False), "")
        self.assertNotIn("offline", self.checks.progress)
        self.assertEqual(self.send(offline=True, clicked=False), "")
        self.assertIn("offline", self.checks.progress)

    def test_missing_refresh_acknowledgement_is_bounded(self):
        self.themes(False)
        for _ in range(4):
            self.assertEqual(self.send(controlled=False), "refresh")
        self.assertEqual(self.send(controlled=False), "")
        self.assertIn("refresh", self.checks.status()["failure"])
        self.themes(True)
        self.assertNotIn("portrait", self.checks.progress)

    def test_landscape_needs_the_gallery(self):
        self.themes(False)
        self.themes(True)
        self.send(wide=True, gallery=False)
        self.assertNotIn("landscape", self.checks.progress)
        self.send(wide=True)
        self.assertIn("landscape", self.checks.progress)


if __name__ == "__main__":
    unittest.main()
