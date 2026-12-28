"""Follow the running desktop through its private XDG and AT-SPI buses."""
import os
from pathlib import Path
import subprocess as sp

import dbus


def exercise(log, portal, relay, until):
    assert (Path("/.dockerenv").is_file() and os.environ.get("DISPLAY") == ":93"
            and os.environ.get("XDG_RUNTIME_DIR") == "/tmp/session")

    def motion(expected):
        lines = [line for line in log.read_text(errors="replace").splitlines()
                 if line.startswith("native reduced motion ")]
        return portal.motion_reads and lines and lines[-1].endswith(str(expected).lower())

    until("initial reduced motion", lambda: motion(True), 4)
    delays = []
    for reduced in (False, True, False, True):
        portal.motion(reduced)
        delays.append(until("reduced motion preference", lambda: motion(reduced), 2))
    print("XDG preference to GPUI frame with motion on/off (ms)", delays)

    bus = dbus.SessionBus().get_object("org.a11y.Bus", "/org/a11y/bus")
    status = dbus.Interface(bus, "org.freedesktop.DBus.Properties")

    def enable(active):
        status.Set("org.a11y.Status", "IsEnabled", dbus.Boolean(active))

    enable(True)
    try:
        verify_controls(portal, relay, until, enable)
    finally:
        enable(False)


def verify_controls(portal, relay, until, enable):
    import pyatspi
    from PIL import ImageGrab

    desktop = pyatspi.Registry.getDesktop(0)

    def visit(node):
        yield node
        for child in node:
            if child is not None:
                yield from visit(child)

    def names():
        return {node.name: node for node in visit(desktop) if node.name}

    def x11(*args):
        return sp.check_output(["xdotool", *map(str, args)], text=True, timeout=3).strip()

    def geometry():
        data = x11("getwindowgeometry", "--shell", window)
        parts = dict(pair.split("=") for pair in data.splitlines())
        return tuple(int(parts[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))

    def bounds(node, frame=pyatspi.DESKTOP_COORDS):
        return tuple(node.queryComponent().getExtents(frame))

    def matches_window():
        frame = names().get("herdr-native")
        return frame and bounds(frame) == geometry()

    def click(node):
        x, y, width, height = bounds(node)
        assert width > 0 and height > 0
        x11("mousemove", x + width // 2, y + height // 2, "click", "1")

    def activate(node):
        action = node.queryAction()
        assert action.nActions and action.doAction(0)

    def editor(label, value):
        def seen():
            node = names().get(label)
            return node and node.queryText().getText(0, -1) == value
        until("AT-SPI editor text", seen, 4)

    def dark_pixels():
        return sum(ImageGrab.grab().getpixel((left + 20, top + 190))) < 300

    until("AT-SPI controls", lambda: "Settings" in names(), 6)
    window = x11("search", "--onlyvisible", "--name", "^herdr-native$")
    x11("windowfocus", window)
    until("initial desktop position", matches_window, 3)
    for dark, left, top, size in [(False, 23, 18, (1090, 720)), (True, 85, 1, (1150, 760))]:
        portal.change(dark)
        until("desktop appearance", lambda: relay.palette["dark"] == dark, 2)
        x11("windowmove", "--sync", window, left, top)
        x11("windowsize", "--sync", window, *size)
        until("geometry", lambda: geometry() == (left, top, *size), 3)
        until("AT-SPI geometry", matches_window, 3)
        until("painted theme", lambda: dark_pixels() == dark, 3)
        initial = names()
        for name in ("Settings", "Files", "Changes", "Terminal", "Attach files", "Send", "Message"):
            x, y, width, height = bounds(initial[name])
            assert (x - left, y - top, width, height) == bounds(initial[name], pyatspi.WINDOW_COORDS)
        text = "dark" if dark else "light"
        assert initial["Message"].queryComponent().grabFocus()
        x11("key", "ctrl+a")
        x11("type", "--delay", "8", text)
        editor("Message", text)
        click(initial["Settings"])
        until("visible settings", lambda: "Search settings" in names(), 4)
        click(names()["Search settings"])
        x11("type", "--delay", "8", "markdown")
        editor("Search settings", "markdown")
        until("filtered settings", lambda: "Markdown preview" in names() and "Window theme" not in names(), 3)
        activate(names()["Close"])
        until("dismissed settings", lambda: "Search settings" not in names(), 3)
        editor("Message", text)
        activate(names()["Settings"])
        until("AT-SPI open", lambda: "Window theme" in names(), 3)
        x11("key", "Escape")
        until("keyboard close", lambda: "Window theme" not in names(), 3)

    # Move while the adapter is detached. Its next tree needs a fresh origin
    # even if no move event will be delivered after activation.
    enable(False)
    # The window's old node is no longer callable after disconnection.
    until("AT-SPI detach", lambda: desktop.childCount == 0, 4)
    x11("windowmove", "--sync", window, 17, 7)
    enable(True)
    until("AT-SPI reattach", matches_window, 5)
    editor("Message", "dark")
    portal.change(False)
    until("light appearance", lambda: not relay.palette["dark"], 2)
    print("AT-SPI and X11 window geometry, editing, keyboard, mouse and reattachment passed")

    if os.environ.get("HERDR_TEST_READER") == "1":
        from reader import listen

        def focused(label):
            def reached():
                node = names().get(label)
                return node and node.getState().contains(pyatspi.STATE_FOCUSED)

            until("reader focus on " + label, reached, 5)

        with listen(until) as hear:
            for dark, word in [(False, "cart"), (True, "shop")]:
                portal.change(dark)
                until("reader theme", lambda: relay.palette["dark"] == dark, 2)
                click(names()["Message"])
                x11("key", "ctrl+a")
                x11("type", "--delay", "45", word)
                editor("Message", word)
                click(names()["Settings"])
                until("preferences", lambda: "Search settings" in names(), 4)
                click(names()["Search settings"])
                focused("Search settings")
                hear("Search settings entry")
                x11("type", "--delay", "45", "editor")
                editor("Search settings", "editor")
                until("filtered editor choices", lambda: "External editor · Default" in names()
                      and "Window theme" not in names(), 4)
                x11("key", "Tab")
                focused("External editor · Default")
                hear("External editor · Default")
                hear("selected radio button")
                x11("key", "Escape")
                hear("Message entry " + word)
                editor("Message", word)
        portal.change(False)
        until("light appearance", lambda: not relay.palette["dark"], 2)
