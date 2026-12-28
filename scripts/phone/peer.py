"""Inside the private, loopback-only container of scripts/test-native-peer."""

from contextlib import ExitStack
import os
from pathlib import Path
import secrets
import shlex
import signal
import subprocess as sp

from ssh import children, spawn, until

CLIENT = Path("/home/node")
SERVER = Path("/tmp/server")
ENGINE = "/native/herdr-native-engine"
NODE = dict(user="node", group="node", extra_groups=())


def environment(home, label):
    return dict(HOME=str(home), SHELL="/bin/sh", PATH=f"{home}/.local/bin:/native:/usr/bin:/bin",
                HERDR_NATIVE_HOME=f"{home}/engine", HERDR_APP_HOME=f"{home}/app",
                HERDR_KIT_STATE=f"{home}/state", HC_SESSION="test-peer-" + label,
                XDG_CONFIG_HOME=f"{home}/config", XDG_STATE_HOME=f"{home}/state",
                HERDR_NATIVE_DEFER_PROBES="1", STAND_IN_HOME=f"{home}/agents")


def sshd(stack, server):
    Path("/run/sshd").mkdir()
    ssh = CLIENT / ".ssh"
    ssh.mkdir(mode=0o700)
    os.chown(ssh, 1000, 1000)
    for path, who in [(ssh / "id_ed25519", NODE), (Path("/tmp/host"), {})]:
        sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", path], check=True, **who)
    # Strict arguments from client::peer must override even these test defaults.
    (ssh / "config").write_text("""
Host 127.0.0.1
    Port 2222
    IdentitiesOnly yes
    StrictHostKeyChecking accept-new
    PermitLocalCommand yes
    LocalCommand touch /home/node/local-command
""")
    Path("/run/known").write_text("[127.0.0.1]:2222 " + Path("/tmp/host.pub").read_text())
    Path("/tmp/sshd.conf").write_text("""
ListenAddress 127.0.0.1
Port 2222
HostKey /tmp/host
PidFile /run/sshd.pid
LogLevel ERROR
PermitRootLogin no
AllowUsers node
PasswordAuthentication no
KbdInteractiveAuthentication no
AuthorizedKeysFile .ssh/id_ed25519.pub
DisableForwarding yes
PermitTTY no
ForceCommand /bin/sh /tmp/desk.sh
""")
    # Keep a pid per authenticated command so unexpected retries are observable.
    # The launcher must select its installation even from a shell whose
    # environment names an unrelated engine.
    env = shlex.join([f"{key}={value}" for key, value in
                      dict(server, HERDR_NATIVE_HOME="/tmp/unused").items()])
    Path("/tmp/desk.sh").write_text("""
set -eu
test "$SSH_ORIGINAL_COMMAND" = 'herdr-native --engine desk'
cd /tmp/server
echo "$$" >> sessions
exec env -i """ + env + " herdr-native --engine desk\n")
    daemon = spawn(stack, "/usr/sbin/sshd", "-D", "-e", "-f", "/tmp/sshd.conf")
    until("loopback SSH", Path("/run/sshd.pid").exists)
    assert daemon.poll() is None


def sessions():
    return [int(pid) for pid in (SERVER / "sessions").read_text().splitlines()]


def exercise(stack):
    client = environment(CLIENT, "client")
    server = environment(SERVER, "server")
    for folder in (SERVER, SERVER / "agents", SERVER / "shop", SERVER / ".local/bin"):
        folder.mkdir(parents=True, mode=0o700)
        os.chown(folder, 1000, 1000)
    (SERVER / ".local/bin/claude").symlink_to("/native/stand-in")
    root = SERVER / ".local/share/herdr-native"
    for folder in (SERVER / ".local/share", root, root / "data", root / "data/engine",
                   root / "data/profile", root / "data/state", root / "updates", root / "versions",
                   root / "versions/test", root / "versions/test/bin"):
        folder.mkdir(mode=0o700)
        os.chown(folder, 1000, 1000)
    identity = root / "identity"
    identity.write_text("dev.herdr-native.desk\n1\n")
    identity.chmod(0o600)
    os.chown(identity, 1000, 1000)
    (root / "current").symlink_to("versions/test")
    (root / "versions/test/bin/herdr-native-engine").symlink_to(ENGINE)
    server["HERDR_NATIVE_HOME"] = str(root / "data/engine")
    nonce = secrets.token_hex(16)
    Path("/run/peer-test").write_text(nonce)
    client["HERDR_NATIVE_PEER_TEST"] = nonce
    sshd(stack, server)

    def kit(*args, check=True):
        result = sp.run([ENGINE, "kit", *args], cwd=SERVER, env=server, timeout=8,
                        check=check, capture_output=True, text=True, **NODE)
        return result.stdout.strip() if result.returncode == 0 else None

    sp.run([ENGINE, "--check", os.environ["TEST_WIRE"]], env=server, check=True, **NODE)
    engine = spawn(stack, ENGINE, "engine", cwd=SERVER, env=server, **NODE)
    until("the private engine", lambda: kit("threads", check=False) is not None)
    kit("project", "add", SERVER / "shop")
    chat = kit("new", "--project", SERVER / "shop", "--agent", "claude",
               "--title", "Confirm delivery", "ask").split()[0]
    until("a synthetic approval", lambda: f"{chat}  claude  asks the user" in kit("threads"))
    peer = spawn(stack, "/native/peer", "--ignored", "--exact", "through_local_ssh", "--nocapture",
                 cwd=CLIENT, env=client, **NODE)
    until("first remote view", lambda: (CLIENT / "cut").exists() or peer.poll() is not None, 25)
    assert peer.poll() is None, "client did not request a disconnect"
    pid, = sessions()
    fd = os.pidfd_open(pid)
    try:
        # Only the test's own SSH command. Keep the underlying engine running.
        cmd = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
        assert cmd == [os.fsencode(root / "current/bin/herdr-native-engine"), b"desk", b""]
        signal.pidfd_send_signal(fd, signal.SIGTERM)
    finally:
        os.close(fd)
    assert peer.wait(timeout=45) == 0
    assert len(sessions()) == 3, "unexpected automatic connection"
    until("all SSH sessions to exit", lambda: not children() and
          not any(Path(f"/proc/{pid}").exists() for pid in sessions()))
    assert not Path("/tmp/unused").exists()
    assert not (CLIENT / "local-command").exists()
    answer = kit("read", chat, "--answer")
    assert answer == "Answer: yes\n\nDone: ask"
    threads = kit("threads")
    assert threads.count("  claude  ") == 2 and "  claude  new" in threads
    sp.run([ENGINE, "stop"], cwd=SERVER, env=server, timeout=12, check=True, **NODE)
    assert engine.wait(timeout=5) == 0
    print("Unknown key refused, SSH cut, stale answer rejected, current answer and one sibling saved.")


if __name__ == "__main__":
    if not Path("/.dockerenv").is_file() or {p.name for p in Path("/sys/class/net").iterdir()} != {"lo"}:
        raise RuntimeError("Run scripts/test-native-peer in an isolated container")
    with ExitStack() as stack:
        exercise(stack)
