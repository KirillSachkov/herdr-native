"""Exercise the installed Linux companion in a private, disposable browser."""
import json
import os
from pathlib import Path
import re
import select
import subprocess as sp
import socket
import time
from contextlib import contextmanager

from .companion import end, until
from .pwa import preview


class Browser:
    def __init__(self, process):
        self.p = process
        self.pending = b""
        self.last = 0

    def call(self, method, session=None, **params):
        self.last += 1
        command = dict(id=self.last, method=method, params=params)
        if session:
            command["sessionId"] = session
        self.p.stdin.write(json.dumps(command).encode() + b"\0")
        self.p.stdin.flush()
        deadline = time.monotonic() + 18
        while True:
            while b"\0" not in self.pending:
                remain = max(0, deadline - time.monotonic())
                if not select.select([self.p.stdout], [], [], remain)[0]:
                    raise RuntimeError(f"No browser reply to {method}")
                data = os.read(self.p.stdout.fileno(), 65536)
                if not data:
                    raise RuntimeError(f"Browser closed during {method}")
                self.pending += data
            line, _, self.pending = self.pending.partition(b"\0")
            reply = json.loads(line)
            if reply.get("id") != self.last:
                continue
            if "error" in reply:
                raise RuntimeError(f"{method} failed: {reply['error']}")
            return reply["result"]

    def attach(self, target):
        return self.call("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]

    def js(self, session, expression):
        result = self.call("Runtime.evaluate", session, expression=expression,
                           awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in result:
            raise RuntimeError(result["exceptionDetails"]["text"])
        return result["result"].get("value")


@contextmanager
def browser():
    paths = ("/usr/lib/chromium/chromium", "/usr/bin/chromium")
    program = next((p for p in paths if os.access(p, os.X_OK)), None)
    if not program:
        raise RuntimeError("The test image has no Chromium")
    # New namespaces and setuid are unavailable inside this locked-down
    # container. Validate its isolation before starting any browser.
    args = [program, "--ozone-platform=x11", "--remote-debugging-pipe", "--no-first-run",
            "--no-default-browser-check", "--disable-background-networking", "--disable-sync",
            "--disable-component-update", "--disable-breakpad", "--disable-gpu",
            "--password-store=basic", "--disable-dev-shm-usage", "--no-sandbox",
            "--user-data-dir=/tmp/home/user", "about:blank"]
    # Use two unshared CDP pipes, never a debugging port. The browser only
    # sees the read-only local test image, the public assets and its own tmpfs.
    log = Path("/tmp/browser.log")
    with log.open("wb") as errors:
        p = sp.Popen(["/bin/sh", "-ec", 'exec 3<&0 4>&1 </dev/null >/dev/null; exec "$@"',
                      "browser", *args], stdin=sp.PIPE, stdout=sp.PIPE, stderr=errors)
    b = Browser(p)
    try:
        yield b
        b.call("Browser.close")
        p.wait(timeout=10)
        assert not p.returncode
    except Exception:
        print(log.read_text(errors="replace")[-1400:])
        raise
    finally:
        end(p)
        p.stdin.close()
        p.stdout.close()


def click(b, page, selector):
    element = json.dumps(selector)
    x, y = b.js(page, f"""(() => {{
        const button = document.querySelector({element}).closest('button');
        button.scrollIntoView({{block: 'center'}});
        const r = button.getBoundingClientRect();
        const x = r.x + r.width / 2, y = r.y + r.height / 2;
        return button.contains(document.elementFromPoint(x,y)) ? [x,y] : null;
    }})()""")
    for event in ("mousePressed", "mouseReleased"):
        b.call("Input.dispatchMouseEvent", page, type=event, x=x, y=y, button="left", clickCount=1)


def theme(b, page, name):
    dark = name == "graphite"
    # Same observable state as the iOS probe, without replacing the installed
    # script, changing system preferences, or emulating a phone.
    state = b.js(page, """(() => {
        const node = document.documentElement, style = getComputedStyle(node);
        return [node.dataset.theme, style.colorScheme, style.getPropertyValue("--chrome").trim(),
                document.querySelector('meta[name=theme-color]').content, localStorage.theme];
    })()""")
    assert state[:2] == [name, "dark" if dark else "light"], state
    assert state[2] == state[3] and state[2] and state[4] == name, state


def change(b, page, name):
    click(b, page, "#settings")
    until("theme controls", lambda: b.js(page, "!!document.querySelector('dialog[open] #themes .auto')"))
    click(b, page, "#themes ." + name)
    until("choice", lambda: b.js(page, "!document.querySelector('dialog[open]')"))
    theme(b, page, name)


def manifest(b, page):
    result = b.js(page, """(async () => {
        const link = document.querySelector('link[rel=manifest]');
        const manifest = await (await fetch(link.href)).json();
        const sizes = [];
        for (const icon of manifest.icons) {
            const image = new Image();
            image.src = new URL(icon.src, link.href);
            await image.decode();
            sizes.push([icon.src,icon.sizes,icon.type,image.naturalWidth,image.naturalHeight]);
        }
        return [manifest.name,manifest.display,manifest.start_url,manifest.scope,sizes];
    })()""")
    assert result[:4] == ["Herdr Kit", "standalone", "/", "/"], result
    assert sorted(result[4]) == [
        [f"/{n}.png", f"{n}x{n}", "image/png", n, n] for n in (192, 512)
    ], result


def launch(b, url):
    # launch returns a tab target on recent Chromium. Attach to its newly
    # loaded page to exercise the DOM and verify a distinct app window.
    def pages():
        return {p["targetId"] for p in b.call("Target.getTargets")["targetInfos"]
                if p["type"] == "page" and p["url"] == url}

    def window(page):
        return b.call("Browser.getWindowForTarget", targetId=page)["windowId"]

    previous = pages()
    old_windows = {window(page) for page in previous}
    b.call("PWA.launch", manifestId=url)
    [target] = until("new app page", lambda: pages() - previous)
    assert window(target) not in old_windows
    app = b.attach(target)
    until("installed login", lambda: b.js(app, "!!document.querySelector('#login .scan')"))
    assert b.js(app, "location.href") == url
    assert b.js(app, "matchMedia('(display-mode:standalone)').matches")
    assert b.js(app, "!!navigator.serviceWorker.controller")
    manifest(b, app)
    return app


def shortcuts():
    share = Path.home() / ".local/share"
    [link] = (share / "applications").glob("*.desktop")
    entry = link.read_text()
    app = re.search(r"--app-id=([a-p]{32})", entry)
    assert app and app[1] in link.name and "Name=Herdr Kit" in entry
    [icon] = (share / "icons/hicolor/512x512/apps").glob("*.png")
    assert app[1] in icon.name
    header = icon.read_bytes()[:24]
    assert header[:8] == b"\x89PNG\r\n\x1a\n" and header[12:16] == b"IHDR"
    assert header[16:] == (512).to_bytes(4, "big") * 2
    return link, icon


def install(url):
    with browser() as b:
        print("Desktop PWA", b.call("Browser.getVersion")["product"])
        tab = b.attach(b.call("Target.createTarget", url=url)["targetId"])
        until("login", lambda: b.js(tab, "!!document.querySelector('#login .scan')"))
        assert not b.js(tab, "matchMedia('(display-mode:standalone)').matches")
        assert b.js(tab, "navigator.serviceWorker.ready.then(w => !!w.active)")
        manifest(b, tab)
        assert not b.call("Page.getInstallabilityErrors", tab)["installabilityErrors"]
        b.call("PWA.install", manifestId=url, installUrlOrBundleUrl=url)
        b.call("PWA.getOsAppState", manifestId=url)
        shortcuts()
        # As in the browser's "Open as window" setting. A regular tab does
        # not count as an installed standalone launch.
        b.call("PWA.changeAppUserSettings", manifestId=url, displayMode="standalone")
        app = launch(b, url)
        change(b, app, "graphite")
        change(b, app, "paper")
        print("Installed, chose Open as window and verified standalone mode and both PNG icons")


def main():
    home = Path("/tmp/home")
    if (os.getenv("HERDR_PHONE_INSTALL_GUEST") != "1" or not Path("/.dockerenv").is_file()
            or os.getuid() != 1000 or Path.home() != home or any(home.iterdir())
            or not os.statvfs("/").f_flag & os.ST_RDONLY or not __debug__
            or not re.search(r"^NoNewPrivs:\s+1$", Path("/proc/self/status").read_text(), re.M)
            or not re.search(r"^CapEff:\s+0+$", Path("/proc/self/status").read_text(), re.M)
            or [link for _, link in socket.if_nameindex()] != ["lo"]):
        raise SystemExit("Run through scripts/test-native-phone-app in a networkless test container")
    for path in (".local/share/applications", ".local/share/icons/hicolor", "Desktop"):
        (home / path).mkdir(parents=True)
    with preview(Path("/probe/mobile"), "/probe/engine") as address:
        url = address + "/"
        install(url)
    # Both processes have terminated. Keep only the isolated installed profile.
    for before, after in (("paper", "graphite"), ("graphite", "paper")):
        with browser() as b:
            saved = shortcuts()
            app = launch(b, url)
            assert b.js(app, "fetch('/absent', {cache:'no-store'}).then(()=>false,()=>true)")
            theme(b, app, before)
            change(b, app, after)
            print(f"Cold standalone launch in {before} with preview stopped, selected {after}")
            if after == "paper":
                b.call("PWA.uninstall", manifestId=url)
                until("desktop cleanup", lambda: not any(p.exists() for p in saved))
                print("Removed the installed shortcut and icon")


if __name__ == "__main__":
    main()
