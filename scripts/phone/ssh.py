"""Inside the two disposable containers created by scripts/test-native-phone-ssh."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import signal
import socket
import subprocess as sp
import sys

from companion import end, until

BRIDGE = Path("/bridge")
ORIGIN = "https://shop.example:8743"
KEY = Path("/home/node/.ssh/id_ed25519")


def spawn(stack, *args, **kwargs):
    proc = sp.Popen(args, stdin=sp.DEVNULL, **kwargs)
    stack.callback(end, proc)
    return proc


def gateway(stack):
    # The gateway has no access to the engine, client private key or user data.
    os.chown(BRIDGE, 1000, 1000)
    BRIDGE.chmod(0o700)
    Path("/run/sshd").mkdir()
    sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", "/tmp/host"], check=True)
    Path("/tmp/sshd.conf").write_text("""
ListenAddress 127.0.0.1
Port 2222
LogLevel ERROR
HostKey /tmp/host
PidFile /tmp/sshd.pid
PermitRootLogin no
AllowUsers node
PasswordAuthentication no
KbdInteractiveAuthentication no
AuthorizedKeysFile /bridge/key.pub
PermitTTY no
AllowAgentForwarding no
PermitOpen 127.0.0.1:18740
PermitListen 127.0.0.1:8741
ForceCommand /bin/sh /tmp/stdio.sh
""")
    Path("/tmp/stdio.sh").write_text("""
test "$SSH_ORIGINAL_COMMAND" = herdr-kit-phone || exit 1
touch /bridge/stdio
exec socat - TCP:127.0.0.1:18740
""")
    daemon = spawn(stack, "/usr/sbin/sshd", "-D", "-e", "-f", "/tmp/sshd.conf")
    # SSH crosses network namespaces over the disposable volume, never a
    # published port. Both real TCP listeners stay on their own loopback.
    spawn(stack, "socat", "UNIX-LISTEN:/bridge/gate,fork,mode=0600,user=node", "TCP:127.0.0.1:2222")
    sp.run(["openssl", "req", "-x509", "-nodes", "-newkey", "rsa:2048", "-days", "1",
            "-subj", "/CN=shop.example", "-addext", "subjectAltName=DNS:shop.example",
            "-keyout", "/tmp/privkey.pem", "-out", "/tmp/fullchain.pem"], check=True, stderr=sp.PIPE)
    # Keep Kit's host and WebSocket forwarding, limits, TLS and headers.
    config = Path("/mobile/nginx.conf").read_text().replace(
        "listen 8743 ssl;", "listen 127.0.0.1:8743 ssl;"
    ).replace("/etc/letsencrypt/live/shop.example", "/tmp")
    Path("/tmp/nginx.conf").write_text("""
daemon off;
pid /tmp/nginx.pid;
error_log stderr crit;
events {}
http {
    access_log off;
    client_body_temp_path /tmp/body;
    proxy_temp_path /tmp/proxy;
    fastcgi_temp_path /tmp/fastcgi;
    uwsgi_temp_path /tmp/uwsgi;
    scgi_temp_path /tmp/scgi;
""" + config + "\n}\n")
    proxy = spawn(stack, "nginx", "-c", "/tmp/nginx.conf")
    until("gateway processes", lambda: all(Path(p).exists() for p in ("/tmp/nginx.pid", "/tmp/sshd.pid", "/bridge/gate")))
    assert daemon.poll() is None and proxy.poll() is None
    (BRIDGE / "known").write_text("[127.0.0.1]:2222 " + Path("/tmp/host.pub").read_text())
    sp.run(["node", "/bench/wss.mjs"], timeout=110, check=True, user="node", group="node")


def children(parent=None):
    """Only ssh processes in the dedicated client container, owned by this test."""
    pids = []
    for path in Path("/proc").glob("[0-9]*/status"):
        try:
            row = dict(line.split(":", 1) for line in path.read_text().splitlines() if ":" in line)
            if row["Name"].strip() == "ssh" and (parent is None or int(row["PPid"]) == parent.pid):
                pids.append(int(path.parent.name))
        except (FileNotFoundError, ProcessLookupError):
            pass
    return pids


class Desktop:
    def __init__(self, stack, name):
        self.home = Path("/tmp") / name
        self.home.mkdir(mode=0o700)
        self.env = dict(
            HOME=self.home, SHELL="/bin/sh", PATH="/usr/bin:/bin", HC_SESSION="test-" + name,
            XDG_STATE_HOME=self.home / "state", XDG_CONFIG_HOME=self.home / "config",
            HERDR_APP_HOME=self.home / "app", HERDR_NATIVE_HOME=self.home / "engine",
            STAND_IN_HOME=self.home / "agents",
        )
        self.process = spawn(stack, "/engine", "engine", env=self.env, cwd=self.home, stdout=sp.DEVNULL)
        until("engine", lambda: self.phone("status", check=False))
        assert not self.phone("status")["configured"]

    def phone(self, *args, check=True):
        reply = sp.run(["/engine", "phone", *args], env=self.env, cwd=self.home, check=check,
                       capture_output=True, timeout=8)
        return json.loads(reply.stdout) if reply.returncode == 0 else None

    def theme(self, dark, chrome):
        # Send the real desktop request to the running engine through its
        # private local socket. Do not write to a theme or appearance file.
        path = self.home / "engine/run/engine"
        with socket.socket(socket.AF_UNIX) as window:
            window.settimeout(4)
            window.connect(str(path))
            window.sendall(path.with_suffix(".key").read_bytes())
            view = window.makefile("rb")
            for request in [
                dict(id=1, do="hello", version=int(os.environ["TEST_WIRE"])),
                dict(id=2, do="phone_theme", palette=dict(dark=dark, colors=[chrome] * 18)),
            ]:
                window.sendall(json.dumps(request).encode() + b"\n")
                while True:
                    reply = json.loads(view.readline())
                    if reply["is"] == "reply" and reply["to"] == request["id"]:
                        assert not reply.get("error")
                        break

    def legacy(self, stack, kind):
        args = {
            "connect": ["connect", "shop", ORIGIN, "Legacy"],
            "generic": ["connect", "shop", ORIGIN],
            "machine": ["connect", "--use-hostname", "shop", ORIGIN],
            "tunnel": ["tunnel", "/mobile", "shop", ORIGIN],
        }[kind]
        path = self.home / kind
        process = spawn(stack, "/engine", "phone", "legacy", *args, cwd=self.home,
                        env=dict(self.env, KIT_ACCESS_FILE=path), stdout=sp.DEVNULL)
        until("legacy access file", lambda: path.exists() and path.stat().st_size)
        assert path.stat().st_mode & 0o777 == 0o600
        address, token = path.read_text().splitlines()
        assert address == ORIGIN and len(token) == 32
        return process, token


def desktop(stack):
    if sp.run(["/engine", "--check", os.environ["TEST_WIRE"]], capture_output=True).returncode:
        raise RuntimeError("Rebuild the Linux engine for this revision of the desktop protocol")
    # OpenSSH uses getpwuid, independent of the test engines' HOME values.
    KEY.parent.mkdir(mode=0o700)
    sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", KEY], check=True)
    until("public server key", lambda: (BRIDGE / "known").exists(), 30)
    (KEY.parent / "known_hosts").write_text((BRIDGE / "known").read_text())
    (BRIDGE / "key.pub").write_text(KEY.with_suffix(".pub").read_text())
    (KEY.parent / "config").write_text("""
Host shop
    HostName 127.0.0.1
    Port 2222
    User node
    IdentitiesOnly yes
    ProxyCommand socat - UNIX-CONNECT:/bridge/gate
""")
    peers = [Desktop(stack, name) for name in ("Shop", "Site")]
    assert not children()
    sock = stack.enter_context(socket.socket(socket.AF_UNIX))
    until("private control socket", lambda: (BRIDGE / "steps").is_socket())
    sock.connect("/bridge/steps")
    sock.settimeout(100)
    for line in sock.makefile():
        verb, *params = json.loads(line)
        answer = True
        if verb == "start":
            answer = []
            for index, peer in enumerate(peers):
                if index == 0:
                    peer.phone("setup", "shop", ORIGIN, "Shop")
                else:
                    assert peer.phone("configure", "--use-hostname", "shop", ORIGIN)["name"] == "cart-shop"
                    assert peer.phone("configure", "shop", ORIGIN)["name"] == "Herdr Native"
                    peer.phone("configure", "--stdio", "shop", ORIGIN, "Site", KEY)
                    peer.phone("on")
                peer.phone("pair")
                until("registered invitation", lambda: peer.phone("status")["offer"]["ready"])
                answer.append(peer.phone("show")["code"])
            assert (BRIDGE / "stdio").is_file()
            legacy, old = peers[0].legacy(stack, "connect")
            anonymous, generic = peers[0].legacy(stack, "generic")
            named, hostname = peers[0].legacy(stack, "machine")
            answer.extend([old, generic, hostname])
        elif verb == "approve":
            index, pin = params
            peer = peers[index]
            request = until("approval", lambda: peer.phone("status")["pending"])
            assert request["pin"] == pin
            peer.phone("approve", request["id"])
        elif verb in ("lost", "ready"):
            for peer in peers:
                until("connection state", lambda: peer.phone("status")["online"] == (verb == "ready"))
        elif verb == "theme":
            index, dark, chrome = params
            peers[index].theme(dark, chrome)
        elif verb == "tunnel":
            for peer in peers:
                peer.phone("off")
            end(legacy)
            end(anonymous)
            end(named)
            until("closed SSH clients", lambda: not children())
            tunnel, answer = peers[0].legacy(stack, "tunnel")
        elif verb == "interrupt":
            pid, = children(tunnel)
            os.kill(pid, signal.SIGTERM)
        elif verb == "close":
            end(tunnel)
            until("closed tunnel", lambda: not children())
        else:
            raise RuntimeError("Unknown test operation")
        sock.sendall((json.dumps(answer) + "\n").encode())
        if verb == "close":
            return
    raise RuntimeError("The gateway stopped early")


if __name__ == "__main__":
    if not Path("/.dockerenv").exists() or set(os.listdir("/sys/class/net")) != {"lo"}:
        raise SystemExit("Run through scripts/test-native-phone-ssh in a networkless container")
    with ExitStack() as stack:
        {"gateway": gateway, "desktop": desktop}[sys.argv[1]](stack)
