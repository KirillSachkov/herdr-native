"""Offline checks for the iOS observer protocol without devices or network sockets."""

from io import BytesIO
from socketserver import BaseServer, ThreadingMixIn
import threading
import unittest
from unittest.mock import Mock, patch

from ios import Checkpoints, observe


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
        state["viewport"] = dict(width=402, height=874, screenHeight=874) if standalone and not wide else None
        state["tap"] = (dict(name="settings", x=352, y=94, width=402, height=874)
                        if changes.get("clicked") is False and not changes.get("offline") else None)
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
        self.assertEqual(self.checks.status()["tap"], {**target, "screenHeight": 874})
        self.send(clicked=False, visible=False)
        self.assertIsNone(self.checks.status()["tap"])
        self.send(clicked=False, tap={**target, "name": "auto"})
        self.assertEqual(self.checks.status()["tap"]["name"], "auto")
        self.send()
        self.assertIsNone(self.checks.status()["tap"])

    def test_portrait_with_status_bar_retains_screen_height_for_the_native_check(self):
        self.themes(False)
        viewport = dict(width=402, height=812, screenHeight=874)
        target = dict(name="settings", x=352, y=32, width=402, height=812)
        self.send(clicked=False, tap=target, viewport=viewport, insets=[0, 0, 34, 0])
        self.assertIn("portrait", self.checks.progress)
        self.assertEqual(self.checks.status()["tap"], {**target, "screenHeight": 874})
        self.send(clicked=False, tap={**target, "name": "auto"}, viewport=viewport, insets=[0, 0, 34, 0])
        self.assertEqual(self.checks.status()["tap"]["name"], "auto")
        self.send(clicked=False)
        self.assertIsNone(self.checks.status()["tap"])

    def test_bad_geometry_never_authorizes_a_tap_or_counts_as_portrait(self):
        self.themes(False)
        target = dict(name="settings", x=352, y=94, width=402, height=874)
        bad = [dict(tap={**target, **change}) for change in (
            dict(name="auto"), dict(x=float("nan")), dict(y=10), dict(x=403), dict(width=360), dict(y=True),
            dict(x=2), dict(y=63))]
        for change in [*bad, dict(viewport={}), dict(viewport={"height": 874}), dict(insets=[0, 0, 34, 0]),
                       dict(insets=[62, 0, 0, 0]), dict(insets=[62, 0, None, 0]), dict(insets=[62]),
                       dict(visible="false"), dict(controlled=1)]:
            with self.subTest(change=change):
                self.send(clicked=False, **change)
                self.assertIsNone(self.checks.status()["tap"])
                self.assertNotIn("portrait", self.checks.progress)
        self.send(clicked=False)
        self.assertIn("portrait", self.checks.progress)
        self.send(clicked=False, tap={"name": "auto"})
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

    def test_only_a_fresh_offline_document_in_the_same_viewport_can_finish(self):
        self.themes(False)
        self.themes(True)
        self.send(wide=True)
        self.assertEqual(self.send(), "offline")
        self.checks.denied.update({"/", "/style.css", "/app.js"})
        for state in [dict(clicked=True), dict(refreshed=True), dict(insets=[62, 0, 0, 0]),
                      dict(viewport=dict(width=402, height=800, screenHeight=874), insets=[0, 0, 34, 0])]:
            self.send(offline=True, **{"clicked": False, **state})
            self.assertNotIn("offline", self.checks.progress)
        self.send(offline=True, clicked=False)
        self.assertIn("offline", self.checks.progress)

    def test_landscape_needs_the_gallery(self):
        self.themes(False)
        self.themes(True)
        for state in [dict(gallery=False), dict(clicked=False), dict(offline=True), dict(insets=[0, 62, 0, 62])]:
            self.send(wide=True, **state)
            self.assertNotIn("landscape", self.checks.progress)
        self.send(wide=True)
        self.assertIn("landscape", self.checks.progress)
        self.assertEqual(self.send(clicked=False), "")
        self.assertFalse(self.checks.stopped)

    def test_listener_waits_for_bounded_requests_before_simulator_teardown(self):
        client = Mock()
        client.makefile.return_value = BytesIO(b"GET /__progress HTTP/1.0\r\nHost: localhost:8123\r\n\r\n")
        started = threading.Event()
        done = threading.Event()

        class InMemoryHTTP(ThreadingMixIn, BaseServer):
            server_port = 8123
            daemon_threads = True  # ThreadingHTTPServer default

            def serve_forever(self):
                self.process_request(client, ("127.0.0.1", 5001))

            def shutdown(self):
                pass

            def finish_request(self, *args):
                started.set()
                done.wait(timeout=0.05)
                super().finish_request(*args)

        with patch("ios.ThreadingHTTPServer", InMemoryHTTP):
            with observe("http://localhost:9000", self.checks):
                self.assertTrue(started.wait(timeout=1))
            try:
                client.settimeout.assert_called_once()
                self.assertGreater(client.settimeout.call_args.args[0], 0)
                self.assertIn(b'"steps": []', client.sendall.call_args.args[0])
            finally:
                done.set()


if __name__ == "__main__":
    unittest.main()
