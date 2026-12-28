"""Exercise GNOME's Settings backend under Xvfb without a desktop login."""
import os
from pathlib import Path
import subprocess as sp

import dbus
from gi.repository import Gio
from PIL import ImageGrab


PATH = "/org/freedesktop/portal/desktop"
DESKTOP = "org.freedesktop.portal.Desktop"
BACKEND = "org.freedesktop.impl.portal.desktop.gnome"
SETTINGS = "org.freedesktop.portal.Settings"
IMPLEMENTATION = "org.freedesktop.impl.portal.Settings"
GROUP = "org.freedesktop.appearance"
KEY = "color-scheme"


def sender(bus, name, executable):
    owner = bus.get_name_owner(name)
    pid = bus.call_blocking("org.freedesktop.DBus", "/org/freedesktop/DBus",
                            "org.freedesktop.DBus", "GetConnectionUnixProcessID", "s", [owner])
    actual = Path(f"/proc/{pid}/exe").readlink().name
    if actual != executable:
        raise RuntimeError(f"{name} belongs to {actual}, expected {executable}")
    return owner


class Gnome:
    def __init__(self):
        # The launcher provides a fresh tmpfs, display and session bus per run.
        private = dict(HOME="/tmp", XDG_RUNTIME_DIR="/tmp/session", DISPLAY=":93",
                       XDG_CONFIG_HOME="/tmp/gnome-config", GSETTINGS_BACKEND="dconf",
                       XDG_CURRENT_DESKTOP="GNOME")
        if not Path("/.dockerenv").exists() or any(os.getenv(k) != v for k, v in private.items()):
            raise RuntimeError("Run scripts/test-native-phone-theme --gnome")
        config = Path(private["XDG_CONFIG_HOME"]) / "xdg-desktop-portal"
        config.mkdir(mode=0o700, parents=True)
        (config / "portals.conf").write_text(
            "[preferred]\ndefault=none\norg.freedesktop.impl.portal.Settings=gnome\n")
        self.point = None
        self.signals = {}
        self.settings = Gio.Settings.new("org.gnome.desktop.interface")
        self.change(False)
        self.bus = dbus.SessionBus()
        surface = self.bus.get_object(DESKTOP, PATH, introspect=False)
        if dbus.Interface(surface, SETTINGS).Read(GROUP, KEY, timeout=10) != 2:
            raise RuntimeError("Expected the portal to start in prefer-light")
        for name, executable, interface in [
            (BACKEND, "xdg-desktop-portal-gnome", IMPLEMENTATION),
            (DESKTOP, "xdg-desktop-portal", SETTINGS),
        ]:
            self.bus.add_signal_receiver(
                self.changed, signal_name="SettingChanged", dbus_interface=interface,
                bus_name=sender(self.bus, name, executable), path=PATH, arg0=GROUP, arg1=KEY,
                interface_keyword="source")
        self.bus.flush()

    def changed(self, _group, _key, value, source):
        self.signals[source] = int(value)

    def change(self, dark):
        self.signals.clear()
        if not self.settings.set_string(KEY, "prefer-dark" if dark else "prefer-light"):
            raise RuntimeError("The private dconf database rejected color-scheme")
        Gio.Settings.sync()

    def confirmed(self, dark):
        mode = 1 if dark else 2
        return self.signals == {IMPLEMENTATION: mode, SETTINGS: mode} and self.painted(dark)

    def painted(self, dark):
        if self.point is None:
            def x11(*args):
                return sp.check_output(["xdotool", *args], text=True, timeout=1).strip()

            window = x11("search", "--onlyvisible", "--name", "^herdr-native$")
            lines = x11("getwindowgeometry", "--shell", window).splitlines()
            bounds = dict(line.split("=", 1) for line in lines)
            self.point = int(bounds["X"]) + 20, int(bounds["Y"]) + 190
        x, y = self.point
        # The sidebar background of the private Xvfb window, in memory only.
        pixel = ImageGrab.grab(bbox=(x, y, x + 1, y + 1), xdisplay=":93").getpixel((0, 0))
        return (sum(pixel[:3]) < 300) == dark
