"""Observe the unpaired phone site on an isolated iOS Simulator."""

from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
from subprocess import SubprocessError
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
        self.light_chrome = None
        self.failure = None
        self.tap = None
        self.requests = {"refresh": 0, "offline": 0}

    def status(self):
        return dict(steps=sorted(self.progress), tap=self.tap, failure=self.failure)

    def record(self, name):
        if name not in self.progress:
            self.progress.add(name)
            print("iOS:", name, "insets", self.last["insets"], flush=True)

    def switch(self, mode):
        self.started = time.monotonic()
        try:
            self.appearance(mode)
        except (OSError, SubprocessError) as error:
            self.failure = f"Cannot switch to {mode}: {error}"

    def changed(self, mode):
        if self.started is None:
            return False
        elapsed = time.monotonic() - self.started
        print(f"iOS: {mode} observed {elapsed:.3f}s after requesting the system switch", flush=True)
        self.started = None
        if elapsed > 2:
            self.failure = f"{mode} took {elapsed:.3f}s (limit 2s)"
            return False
        self.record(mode)
        return True

    def theme(self, state, prefix):
        if not state["clicked"]:
            return
        if prefix + "clicked" not in self.progress:
            if not state["dark"]:
                self.light_chrome = state["chrome"]
                self.record(prefix + "clicked")
                self.switch("dark")
        elif prefix + "dark" not in self.progress:
            if state["dark"] and state["chrome"] != self.light_chrome and self.changed(prefix + "dark"):
                self.switch("light")
        elif not state["dark"] and state["chrome"] == self.light_chrome:
            self.changed(prefix + "light")

    def reload(self, action):
        self.requests[action] += 1
        if self.requests[action] > 4:
            self.failure = f"No acknowledgement for {action} after four attempts"
            return ""
        return action

    def update(self, state):
        if self.failure:
            return ""
        self.last = state
        if state["standalone"]:
            self.tap = None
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
            if "light" not in self.progress:
                self.record("safari")
                self.theme(state, "")
            return ""
        if "light" not in self.progress:
            return ""
        if not state["controlled"]:
            # The installed app may have its own new worker. Only the next
            # document can acknowledge a refresh. Never loop if it fails.
            if not (state["refreshed"] or state["offline"] or self.stopped):
                return self.reload("refresh")
            return ""
        top, right, bottom, left = state["insets"]
        if state["wide"]:
            if state["gallery"] and min(right, left, bottom) > 0 and "app-light" in self.progress:
                self.record("landscape")
        elif min(top, bottom) > 0:
            if "portrait" not in self.progress:
                if state["clicked"] or state["dark"] or state["offline"] or not state["tap"]:
                    return ""
                self.record("portrait")
            if "app-light" not in self.progress:
                self.tap = state["tap"]
                self.theme(state, "app-")
            elif "landscape" in self.progress:
                if not state["offline"]:
                    self.stopped = True
                    return self.reload("offline")
                if self.stopped and {"/", "/style.css", "/app.js"} <= self.denied:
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
    # A timed-out POST can still be running simctl when the retry arrives.
    lock = threading.Lock()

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
            with lock:
                action = checks.update(state)
            self.reply(action.encode())

        def do_GET(self):
            if self.headers.get("Host") != host:
                return self.send_error(403)
            if self.path == "/__progress":
                with lock:
                    status = checks.status()
                return self.reply(json.dumps(status).encode(), "application/json",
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
