"""A private portal and engine socket around the real Linux GPUI window."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess as sp
import sys
import tempfile
import time

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib


INTERFACE = "org.freedesktop.portal.Settings"
APPEARANCE = "org.freedesktop.appearance"
KEY = "color-scheme"
GNOME = sys.argv[1:] == ["--gnome"]
ACCESSIBILITY = not GNOME and os.environ.get("HERDR_TEST_DESKTOP") == "1"


class Settings(dbus.service.Object):
    mode = 2
    reads = 0
    reduced = True
    motion_reads = 0

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        if interface == INTERFACE and name == "version":
            return dbus.UInt32(2)
        raise dbus.DBusException("unknown property")

    @dbus.service.method(INTERFACE, in_signature="ss", out_signature="v")
    def Read(self, group, name):
        if (group, name) == (APPEARANCE, KEY):
            self.reads += 1
            return dbus.UInt32(self.mode)
        if ACCESSIBILITY and (group, name) == (APPEARANCE, "reduced-motion"):
            self.motion_reads += 1
            return dbus.UInt32(self.reduced)
        if name == "cursor-size":
            return dbus.Int32(24)
        if name == "cursor-theme":
            return "default"
        if name == "button-layout":
            return ":minimize,maximize,close"
        raise dbus.DBusException("unknown setting")

    @dbus.service.signal(INTERFACE, signature="ssv")
    def SettingChanged(self, group, name, value):
        pass

    def change(self, dark):
        self.mode = 1 if dark else 2
        self.SettingChanged(APPEARANCE, KEY, dbus.UInt32(self.mode))

    def motion(self, reduced):
        self.reduced = reduced
        self.SettingChanged(APPEARANCE, "reduced-motion", dbus.UInt32(reduced))


@contextmanager
def window(root, log):
    app = root / "app"
    app.mkdir()
    (app / "settings.json").write_text(json.dumps({"appearance": "system", "telemetry": False}))
    env = dict(os.environ, HOME=str(root), SHELL="/bin/sh", HERDR_APP_HOME=str(app),
               HC_SESSION="test-" + root.name, HERDR_NATIVE_HOME=str(root / "state"),
               HERDR_NATIVE_DEFER_PROBES="1", HERDR_NATIVE_DRAWN="1",
               HERDR_APP_NO_SOUND="1", HERDR_TELEMETRY="0")
    with log.open("wb") as out, sp.Popen(["/native/herdr-app", "--native"], cwd=root,
                                         env=env, stdin=sp.DEVNULL, stderr=out) as child:
        try:
            yield child
        except BaseException:
            print(log.read_text(errors="replace")[-2000:])
            raise
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(5)
                except sp.TimeoutExpired:
                    child.kill()
                    child.wait()


class Relay:
    """Observe what the phone worker receives. No real engine or keys are mounted."""
    def __init__(self, root, server):
        self.address = root / "state/run/engine"
        self.address.parent.mkdir(parents=True)
        self.key = secrets.token_hex(16).encode()
        self.address.with_suffix(".key").write_bytes(self.key + b"\n")
        server.bind(str(self.address))
        server.listen(1)
        server.setblocking(False)
        self.server = server
        self.peer = None
        self.data = b""
        self.palette = None
        self.frames = 0

    def step(self):
        try:
            if self.peer is None:
                self.peer, _ = self.server.accept()
                self.peer.setblocking(False)
            part = self.peer.recv(65536)
        except BlockingIOError:
            return
        assert part, "desktop disconnected"
        self.data += part
        while b"\n" in self.data:
            line, self.data = self.data.split(b"\n", 1)
            if self.key:
                assert line == self.key
                self.key = None
                continue
            request = json.loads(line)
            if request["do"] == "phone_theme":
                self.palette = request["palette"]
                self.frames += 1
                assert len(self.palette["colors"]) == 18
            answer = {"is": "reply", "to": request["id"]}
            self.peer.sendall(json.dumps(answer).encode() + b"\n")


def measure(root, portal, server):
    log = root / "window.log"
    relay = Relay(root, server)
    context = GLib.MainContext.default()
    changes = []

    def until(what, ready, limit, start=None):
        if start is None:
            start = time.monotonic()
        while time.monotonic() - start < limit:
            assert child.poll() is None, "window exited"
            context.iteration(False)
            relay.step()
            if ready():
                elapsed = time.monotonic() - start
                if elapsed <= limit:
                    return round(elapsed * 1000)
                break
            time.sleep(.002)
        state = portal.signals if GNOME else f"{portal.reads} reads"
        raise RuntimeError(f"No {what} after {limit}s. Portal {state}, palette {relay.palette}")

    def replace(path, value):
        temp = path.with_suffix(".tmp")
        temp.write_text(json.dumps(value))
        temp.replace(path)

    def accent(name, expected, dark):
        return until(name, lambda: relay.palette["dark"] == dark
                     and relay.palette["colors"][7] == expected, 2)

    def appearance(dark, expected=None):
        previous = relay.frames

        def reached():
            return (relay.frames > previous and relay.palette["dark"] == dark
                    and (expected is None or relay.palette["colors"][7] == expected)
                    and (not GNOME or portal.confirmed(dark)))

        start = time.monotonic()
        portal.change(dark)
        elapsed = until("appearance change", reached, 2, start)
        changes.append(elapsed)
        return elapsed

    try:
        with window(root, log) as child:
            def opened():
                return ((GNOME or portal.reads) and relay.palette and not relay.palette["dark"]
                        and any(line.startswith("drawn ") and int(line.split()[1]) > 0
                                for line in log.read_text(errors="replace").splitlines()))

            until("light window", opened, 30)
            if GNOME:
                until("light GPUI background", lambda: portal.painted(False), 2)
            if ACCESSIBILITY:
                from access import exercise
                exercise(log, portal, relay, until)
            light = relay.palette["colors"]
            times = []
            for dark in (True, False):
                times.append(appearance(dark))
                assert (relay.palette["colors"] != light) == dark
            settings = root / "app/settings.json"
            prefs = {"appearance": "system", "colors": {"accent": "#105ea2"}, "telemetry": False}
            replace(settings, prefs)
            times.append(accent("light accent", 0x105EA2FF, False))
            times.append(appearance(True, 0x105EA2FF))
            prefs["colors"]["accent"] = "#5dcaa2"
            replace(settings, prefs)
            times.append(accent("second replacement", 0x5DCAA2FF, True))
            theme = root / "app/themes/shop.json"
            theme.parent.mkdir(exist_ok=True)
            palette = dict(background="#141618", foreground="#fffafa", selection="#333333",
                           ansi=["#dccaba"] * 16, colors={"accent": "#5c715a"})
            replace(theme, palette)
            replace(settings, {"appearance": "system", "theme": "shop", "telemetry": False})
            times.append(accent("custom theme", 0x5C715AFF, True))
            # Editors can briefly leave an invalid file behind. Keep the last good colours.
            previous = relay.frames
            started = time.monotonic()
            theme.write_text("{")
            until("unchanged palette", lambda: time.monotonic() - started > .35, 1)
            assert relay.frames == previous
            palette["colors"]["accent"] = "#ab825a"
            replace(theme, palette)
            times.append(accent("repaired theme", 0xAB825AFF, True))
            layout = root / "app/layouts/kit.json"
            style = json.loads(layout.read_text())
            style["colors"] = {"accent": "#fa0077"}
            replace(layout, style)
            times.append(accent("layout override", 0xFA0077FF, True))
            replace(settings, prefs)
            times.append(appearance(False, 0xFA0077FF))
            if GNOME:
                print("GSettings via GNOME portal to GPUI pixels and PhoneTheme, dark/light twice (ms)", changes)
            print("Linux GPUI to PhoneTheme, XDG dark/light, light edit, dark, dark edit, custom/repair, layout/light (ms)",
                  times)
    finally:
        if relay.peer:
            relay.peer.close()


if __name__ == "__main__":
    if not Path("/.dockerenv").exists() or not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        raise SystemExit("Use scripts/test-native-phone-theme with an isolated session")
    os.umask(0o077)
    DBusGMainLoop(set_as_default=True)
    if GNOME:
        from gnome import Gnome
        portal = Gnome()
    else:
        name = dbus.service.BusName("org.freedesktop.portal.Desktop", dbus.SessionBus(), do_not_queue=True)
        portal = Settings(name, "/org/freedesktop/portal/desktop")
    with tempfile.TemporaryDirectory(prefix="phone-") as directory, socket.socket(socket.AF_UNIX) as server:
        measure(Path(directory), portal, server)
