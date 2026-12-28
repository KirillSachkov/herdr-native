"""Observe the unpaired phone site on an isolated iOS Simulator."""

from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import threading
import time
from urllib.parse import urlparse


class Checkpoints:
    def __init__(self, appearance):
        self.appearance = appearance
        self.progress = set()
        self.stopped = False
        self.denied = set()
        self.last = {}
        self.started = None

    def record(self, name):
        if name not in self.progress:
            self.progress.add(name)
            print("iOS:", name, "insets", self.last["insets"], flush=True)

    def switch(self, mode):
        self.appearance(mode)
        self.started = time.monotonic()

    def changed(self, mode):
        if self.started is None:
            return False
        elapsed = time.monotonic() - self.started
        print(f"iOS: {mode} observed {elapsed:.3f}s after the system switch", flush=True)
        self.started = None
        if elapsed > 2:
            return False
        self.record(mode)
        return True

    def update(self, state):
        self.last = state
        if not (state["installed"] and state["reduced"] and state["still"] and
                state["noSpinner"] and state["visible"] and state["padded"]):
            return ""
        if state["meta"] != state["chrome"] or not state["chrome"]:
            return ""
        if state["dark"]:
            if (state["theme"], state["scheme"]) != ("graphite", "dark"):
                return ""
        elif (state["theme"], state["scheme"]) != ("paper", "light"):
            return ""
        if not state["standalone"]:
            self.record("safari")
            if state["clicked"]:
                if not state["dark"] and "clicked" not in self.progress:
                    self.record("clicked")
                    self.switch("dark")
                elif state["dark"] and "dark" not in self.progress and self.changed("dark"):
                    self.switch("light")
                elif not state["dark"] and "dark" in self.progress:
                    self.changed("light")
            return ""
        if not state["controlled"]:
            if "warming" not in self.progress:
                # The installed app has a store of its own. Obtain control from
                # its own newly installed worker before any offline navigation.
                self.record("warming")
                return "refresh"
            return ""
        top, right, bottom, left = state["insets"]
        if state["wide"]:
            if min(right, left, bottom) > 0 and "portrait" in self.progress:
                self.record("landscape")
        elif min(top, bottom) > 0:
            self.record("portrait")
            if "landscape" in self.progress:
                if not self.stopped:
                    self.stopped = True
                    return "offline"
                if state["offline"] and {"/", "/style.css", "/app.js"} <= self.denied:
                    self.record("offline")
        return ""


@contextmanager
def observe(native, checks):
    """Serve Native assets unchanged except for an observer appended to app.js.

    The only routes left after disconnection are the observer's POST and
    XCTest's progress query. Every request for the app itself loses its TCP
    connection, including requests from the service worker.
    """
    probe = Path(__file__).with_name("ios-probe.js").read_bytes()
    target = urlparse(native)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def reply(self, body, kind="text/plain", headers=()):
            self.send_response(200)
            for name, value in headers:
                self.send_header(name, value)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            if (self.path != "/__state" or self.headers.get("Host") != host or
                    self.headers.get("Origin") != "http://" + host):
                return self.send_error(403)
            size = int(self.headers.get("Content-Length", "0"))
            if not 0 < size < 4096:
                return self.send_error(400)
            state = json.loads(self.rfile.read(size))
            self.reply(checks.update(state).encode())

        def do_GET(self):
            if self.headers.get("Host") != host:
                return self.send_error(403)
            if self.path == "/__progress":
                return self.reply(" ".join(sorted(checks.progress)).encode(),
                                  headers=[("Cache-Control", "no-store")])
            if checks.stopped:
                checks.denied.add(self.path)
                self.close_connection = True
                return
            connection = HTTPConnection("127.0.0.1", target.port, timeout=5)
            try:
                connection.request("GET", self.path, headers={"Host": target.netloc})
                response = connection.getresponse()
                if response.status != 200:
                    return self.send_error(response.status)
                body = response.read()
                if self.path == "/app.js":
                    body += b"\n" + probe
                headers = [(k, v) for k, v in response.getheaders()
                           if k.lower() not in ("connection", "content-type", "content-length")]
                self.reply(body, response.getheader("Content-Type"), headers)
            finally:
                connection.close()

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        host = f"localhost:{server.server_port}"
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield "http://" + host
        finally:
            server.shutdown()
            thread.join()
