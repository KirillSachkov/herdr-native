"""Start only the Native static preview, with no possible connection to a real engine."""

from contextlib import ExitStack, contextmanager
from pathlib import Path
import re
import socket
import subprocess as sp
import tempfile

from .companion import Browser, end, until


@contextmanager
def preview(mobile, binary):
    binary = Path(binary).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="hn-pwa.", dir="/tmp") as name, \
            socket.socket(socket.AF_UNIX) as engine:
        root = Path(name).resolve()
        (root / "run").mkdir(mode=0o700)
        (root / "engine.lock").touch()
        engine.bind(str(root / "run/engine"))
        access = root / "preview.txt"
        env = dict(HOME=root, HERDR_KIT_STATE=root, KIT_ACCESS_FILE=access,
                   HERDR_APP_HOME=root / "profile", HC_SESSION="test-" + root.name[-8:])
        child = sp.Popen([binary, "phone", "legacy", "preview", mobile, "--port", "0"],
                         cwd=root, env=env, stdin=sp.DEVNULL, stdout=sp.DEVNULL)
        try:
            def ready():
                if child.poll() is not None:
                    raise RuntimeError("The Native preview exited before starting")
                if access.exists():
                    lines = access.read_text().splitlines()
                    if len(lines) == 2 and re.fullmatch(r"http://localhost:\d+", lines[0]):
                        return lines[0]
            yield until("Native loopback preview", ready)
        finally:
            end(child)


def offline_shell(mobile, binary, browser):
    b = Browser(*browser)
    with ExitStack() as session:
        with preview(mobile, binary) as origin:
            b.call("open", origin + "/style.css")
            session.callback(b.close)
            b.snap()
            # Install bad entries BEFORE first registration at this fresh origin.
            assert b.js("""(async () => {
                for (const name of ["kit-shell-v8", "kit-shell-v10", "unrelated"]) {
                    const cache = await caches.open(name);
                    await cache.put("/", new Response("obsolete", {headers: {"Content-Type": "text/html"}}));
                }
                return true;
            })()""")
            b.snap()
            b.call("open", origin)
            b.wait("!!document.querySelector('#login .scan')")
            assert b.js("navigator.serviceWorker.ready.then(worker => !!worker.active)")
            b.call("reload")
            b.wait("!!navigator.serviceWorker.controller")
        # Stop the preview first. Browser offline emulation alone can still
        # allow a network request from a worker in its own process.
        b.call("set", "offline", "on")
        b.snap()
        b.call("reload")
        b.wait("!navigator.onLine && !!document.querySelector('#login .scan')")
        assert b.js("caches.open('unrelated').then(c => c.match('/')).then(r => r.text())") == "obsolete"
        b.click("#settings")
        b.wait("!!document.querySelector('dialog[open] #themes .auto')")
        print("Native shell reopens after skipping releases with the preview stopped", flush=True)
