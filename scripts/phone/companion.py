"""Loopback smoke tests with the original companion and two disposable engines."""

from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import re
import shutil
import sys
import socket
import subprocess as sp
import tempfile
import time

HERE = Path(__file__).resolve().parent


def until(what, condition, seconds=12):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if result := condition():
            return result
        time.sleep(0.06)
    raise RuntimeError(f"Timeout waiting for {what}")


def end(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(6)
        except sp.TimeoutExpired:
            process.kill()
            process.wait()


@contextmanager
def relay(mobile, tmp, env):
    ports = tmp / "ports"
    hub = sp.Popen(["node", HERE / "hub.mjs", mobile / "hub.js", ports],
                   cwd=tmp, env=env, stdin=sp.DEVNULL, stdout=sp.DEVNULL)
    try:
        until("companion", ports.is_file)
        yield json.loads(ports.read_text())
    finally:
        end(hub)


class Computer:
    def __init__(self, base, test, ports, name):
        self.home = Path(base).resolve()
        self.status = self.home / "phone-check/status"
        self.engine = Path("target/debug/herdr-native-engine").resolve()
        app = self.home / "Herdr Native Demo.app/Contents/MacOS/stand-in"
        home = self.home / "home"
        tools = home / ".local/bin"
        for p in (app.parent, tools, home / "shop", home / "site"):
            p.mkdir(parents=True)
        for directory in ("engine", "profile", "agents", "state"):
            (self.home / directory).mkdir()
        shutil.copy("target/debug/examples/stand-in", app)
        for agent in ("claude", "codex", "cursor-agent", "agent", "gemini", "opencode"):
            (tools / agent).symlink_to(app)
        label = self.home.name.split(".")[-1]
        (self.home / "session").write_text(label)
        self.env = dict(HOME=home, SHELL="/bin/sh", PATH=f"{tools}:/usr/bin:/bin",
                        HC_SESSION=f"test-{label}", STAND_IN_HOME=self.home / "agents",
                        HERDR_APP_HOME=self.home / "profile", HERDR_NATIVE_PREVIEW=app,
                        HERDR_NATIVE_HOME=self.home / "engine", XDG_STATE_HOME=self.home / "state",
                        XDG_CONFIG_HOME=home / ".config")
        for path in ["model-options", "extra-questions"]:
            (self.home / "agents" / path).touch()
        if name == "Site":
            (self.home / "agents/logged-out").touch()
        self.cwd = home / "shop"
        self.test = test
        self.test_env = dict(self.env, HERDR_PHONE_DEMO=self.home, HERDR_PHONE_LABEL=name,
                             HERDR_PHONE_SITE=str(ports["port"]), HERDR_PHONE_UPLINK=str(ports["up"]))
        self.controller = self.process = None

    def kit(self, *args, check=True):
        result = sp.run([self.engine, "kit", *args], env=self.env, cwd=self.cwd,
                        timeout=10, capture_output=True, text=True)
        if check:
            result.check_returncode()
        return result.stdout.strip() if result.returncode == 0 else None

    def current(self):
        if self.controller.poll() is not None or self.process.poll() is not None:
            raise RuntimeError("The test desktop stopped unexpectedly")
        return json.loads(self.status.read_text()) if self.status.exists() else {}

    def start(self):
        null = dict(stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        self.process = sp.Popen([self.engine, "engine"], env=self.env, cwd=self.cwd, **null)
        until("engine", lambda: self.kit("threads", check=False) is not None)
        for folder in ("shop", "site"):
            self.kit("project", "add", self.cwd.parent / folder)
        for agent, project, title, first in [
            ("claude", "shop", "Delivery schedule", "steps"),
            ("codex", "site", "Website review", "check the price"),
            ("claude", "shop", "Confirm delivery", "ask"),
        ]:
            self.kit("new", "--project", self.cwd.parent / project, "--agent", agent, "--title", title, first)
        self.controller = sp.Popen([self.test, "phone_in_a_disposable_preview", "--ignored"],
                                   env=self.test_env, **null)
        until("registered invitation", lambda: (self.current().get("offer") or {}).get("ready"))
        return self

    def command(self, name):
        tmp = self.status.with_name("command")
        tmp.write_text(name)
        tmp.replace(self.status.with_name("request"))
        until("desktop action", lambda: not self.status.with_name("request").exists())

    def close(self):
        if self.controller and self.controller.poll() is None:
            try:
                self.command("exit")
                self.controller.wait(5)
            except (RuntimeError, sp.TimeoutExpired):
                end(self.controller)
        if self.process and self.process.poll() is None:
            try:
                for line in (self.kit("threads", check=False) or "").splitlines():
                    chat = line.partition(" ")[0]
                    if re.fullmatch(r"[a-f0-9-]{8,}", chat):
                        self.kit("close", "--confirmed", chat, check=False)
            finally:
                end(self.process)
        # Release only the durable helpers bound to this private engine.
        for sock in (self.home / "engine").rglob("*"):
            if not sock.is_socket() or sock.name.startswith("engine"):
                continue
            try:
                with socket.socket(socket.AF_UNIX) as peer:
                    peer.settimeout(4)
                    peer.connect(str(sock))
                    peer.sendall(b"after 0\nend\nack 18446744073709551615\n")
                    while peer.recv(4096):
                        pass
            except OSError:
                pass

class Browser:
    """A fresh, explicitly named headless session. Keep invitations out of argv and logs."""

    def __init__(self, namespace, session):
        self.tool = ["agent-browser", "--namespace", namespace, "--session", session]
        self.env = dict(os.environ, AGENT_BROWSER_DEFAULT_TIMEOUT="6500")

    def call(self, *args, script=None):
        p = sp.run([*self.tool, *args, "--json"], env=self.env, input=script, text=True,
                   capture_output=True, timeout=30)
        if p.returncode:
            raise RuntimeError(f"agent-browser {args[0]} failed")
        result = json.loads(p.stdout)
        if args[0] == "batch":
            if not all(item["success"] for item in result):
                raise RuntimeError("agent-browser batch failed")
            return result
        if not result["success"]:
            raise RuntimeError(f"agent-browser {args[0]} failed")
        return result["data"]

    def snap(self):
        return self.call("snapshot", "-i")["snapshot"]

    def js(self, code):
        return self.call("eval", "--stdin", script=code).get("result")

    def wait(self, expression):
        self.call("wait", "--fn", expression)
        self.snap()

    def click(self, selector):
        self.call("click", selector)
        self.snap()

    def choose(self, words, n=0):
        def match():
            refs = [re.search(r"ref=(e\d+)", line) for line in self.snap().splitlines()
                    if words in line and "button " in line and "disabled" not in line]
            return len(refs) > n and refs[n]
        ref = until(f"button {words}", match)
        self.click("@" + ref.group(1))

    def open_finished(self, label):
        # A burst of replies can replace every row after the snapshot.
        # Resolve the completed thread by its name at click time.
        selector = f'nav .thread[aria-label^={json.dumps(label + ",")}]:has(.done)'
        self.wait(f'document.querySelectorAll({json.dumps(selector)}).length === 1')
        self.click(selector)
        self.wait("!document.querySelector('main').hidden")

    def fill(self, selector, text):
        self.call("fill", selector, text)
        self.snap()

    def safe_area(self):
        # Headless Chromium has no notch. Substitute four nonzero inset
        # values in the companion's actual padding rule for this layout pass.
        assert self.js(r"""(() => {
            const body = Array.from(document.styleSheets).flatMap(s => [...s.cssRules])
                .find(rule => rule.selectorText === 'body' && rule.cssText.includes('safe-area'));
            if (!body) return false;
            const insets = {top:44, right:16, bottom:34, left:16};
            const saved = body.style.cssText;
            try {
                body.style.cssText = saved.replace(/env\(safe-area-inset-(\w+)\)/g, (_,k) => insets[k]+'px');
                const style = getComputedStyle(document.body);
                const boxes = Array.from(document.querySelectorAll('button'), b => b.getBoundingClientRect())
                    .filter(r => r.width && r.height);
                return style.padding === '44px 16px 34px' && boxes.length >= 4 &&
                    boxes.every(r => r.top >= 44 && r.bottom <= innerHeight - 34 &&
                        r.left >= 16 && r.right <= innerWidth - 16 &&
                        r.width >= 36 && r.height >= 36) &&
                    boxes.filter(r => r.width >= 44 && r.height >= 44).length > boxes.length / 2;
            } finally { body.style.cssText = saved; }
        })()""")

    def touch_targets(self, selector, minimum=1):
        test = (HERE / "touch.js").read_text()
        try:
            for width, height, top, side, bottom in [
                (320, 568, 25, 0, 20), (390, 844, 44, 16, 34),
                (667, 375, 0, 45, 21), (844, 390, 0, 64, 21),
            ]:
                self.call("set", "viewport", str(width), str(height))
                self.snap()
                area = dict(top=top, left=side, right=side, bottom=bottom)
                result = self.js(f"({test})({json.dumps(selector)},{minimum},{json.dumps(area)})")
                assert result == "ok", (selector, width, height, result)
        finally:
            self.call("set", "viewport", "390", "844")
            self.snap()

    def palette(self, host, command, base, colour):
        # Start before the desktop command, including the controller's
        # 100 ms tick. End on the matching DOM mutation, not the next poll.
        assert self.js(f"""(() => {{
            const root = document.documentElement;
            const start = performance.now();
            window.mobileLatency = null;
            const observer = new MutationObserver(() => {{
                if (root.dataset.theme !== {json.dumps(base)} ||
                    root.style.getPropertyValue('--chrome') !== {json.dumps(colour)}) return;
                window.mobileLatency = performance.now() - start;
                observer.disconnect();
            }});
            observer.observe(root, {{attributes:true}});
            return true;
        }})()""")
        host.command(command)
        self.wait("window.mobileLatency !== null")
        elapsed = self.js("window.mobileLatency")
        assert 0 < elapsed < 2000, (command, elapsed)
        print(f"  desktop {command} applied in {elapsed:.0f} ms", flush=True)

    def set_up(self, origin, folder, language, theme):
        init = folder / "camera.js"
        init.write_text((HERE / "camera.js").read_text().replace("LANGUAGE", language))
        # On desktop Chromium, setting a small viewport alone does not
        # register the element's ontouchstart and ontouchend handlers.
        self.call("--args", "--touch-events=enabled", "--init-script", init, "open", origin)
        assert self.js("'ontouchstart' in HTMLElement.prototype")
        self.call("set", "viewport", "390", "844")
        self.call("set", "media", theme, "reduced-motion")
        self.wait("document.querySelector('#login .scan') !== null")
        self.wait("!!navigator.serviceWorker && !!document.querySelector('[rel=manifest]')")
        assert self.js("navigator.serviceWorker.ready.then(worker => !!worker.active)")
        self.call("reload")
        self.wait("!!navigator.serviceWorker.controller")
        # Poison only a disposable local cache with a stale shell. The online
        # request must replace it before the next offline navigation.
        assert self.js("""(async () => {
            const name = (await caches.keys()).find(k => k.startsWith('kit-shell-'));
            const cache = await caches.open(name);
            await cache.put('/', new Response('stale'));
            if (await (await caches.match('/')).text() !== 'stale') return false;
            const fresh = await (await fetch('/')).text();
            return fresh.includes('id="login"') && fresh === await (await cache.match('/')).text();
        })()""")
        self.call("set", "offline", "on")
        try:
            self.call("reload")
            self.wait("!navigator.onLine && !!document.querySelector('#login .scan')")
            assert self.js("matchMedia('(prefers-reduced-motion: reduce)').matches")
            assert self.js("document.documentElement.scrollWidth <= innerWidth && innerWidth === 390")
            assert self.js("!document.getAnimations().length")
            assert self.js("parseInt(getComputedStyle(document.body).paddingBottom) >= 8")
            assert self.js("""(async () => {
                const app = await (await fetch(document.querySelector('[rel=manifest]').href)).json();
                if (app.display !== 'standalone' || app.start_url !== '/' || app.scope !== '/') return false;
                for (const n of [192, 512]) {
                    const icon = app.icons.find(i => i.sizes === n+'x'+n && i.type === 'image/png');
                    const image = await createImageBitmap(await (await fetch(icon.src)).blob());
                    if (image.width !== n || image.height !== n) return false;
                    image.close();
                }
                return true;
            })()""")
            self.safe_area()
        finally:
            self.call("set", "offline", "off")
        self.wait("navigator.onLine")
        print("  fresh and offline shell, icons, simulated safe areas and reduced motion at 390 px", flush=True)
        assert self.js("document.documentElement.lang") == language
        assert self.js("document.querySelector('#key').type") == "password"
        self.click("#reveal")
        assert self.js("document.querySelector('#key').type") == "text"
        self.click("#reveal")
        self.click("#login .scan")
        self.wait("document.querySelector('#scanner[open] video')?.hidden === true")
        self.click("#scanner button")
        self.click("#settings")
        self.choose("Paper" if theme == "light" else "Graphite")
        assert self.js("localStorage.getItem('theme')") == ("paper" if theme == "light" else "graphite")

    def pair(self, host, way):
        status = host.current()
        if way == "manual":
            code = json.dumps(status["code"])
            assert self.js(f"""const f=document.querySelector('#key');
                f.value={code}.match(/.{{1,4}}/g).join('-');
                f.dispatchEvent(new Event('input',{{bubbles:true}})); f.type==='password'""")
            self.click("#login button[type=submit]")
        elif way == "camera":
            self.click("nav button.pair")
            self.js("window.invite=" + json.dumps(status["rows"]) + ";true")
            self.click("#sheet .scan")
        else:
            self.js("location.hash='pair='+" + json.dumps(status["code"]) + ";true")
        self.wait("!!document.querySelector('#verify[open] output')?.textContent")
        assert self.js("location.hash === ''")
        if way == "camera":
            assert self.js("window.stream.getTracks().every(t => t.readyState === 'ended')")
        pending = until("approval", lambda: host.current().get("pending"))
        pin = self.js("document.querySelector('#verify output').textContent.replaceAll(' ','')")
        if not re.fullmatch(r"\d{6}", pin) or pending["pin"] != pin:
            raise RuntimeError("The displays disagree")
        assert not host.current()["devices"]
        host.command("approve " + pending["id"])
        self.wait("!document.querySelector('#verify[open]')")
        until("accepted phone", lambda: any(d["connected"] for d in host.current()["devices"]))
        print(f"  {way} pairing, matching six digits", flush=True)

    def back(self):
        self.click("#back")
        self.wait("!document.querySelector('#home').hidden")

    def close(self):
        self.call("close")

def smoke(mobile, tmp, env, test, browser, language, theme):
    print(f"Companion {language}, {theme}", flush=True)
    with ExitStack() as stack:
        ports = stack.enter_context(relay(mobile, tmp, env))

        def computer(name):
            root = stack.enter_context(tempfile.TemporaryDirectory(prefix="hn-demo.", dir="/tmp"))
            host = Computer(root, test, ports, name)
            host.test_env.update(HERDR_PHONE_LANGUAGE=language[:2], HERDR_PHONE_THEME=theme)
            stack.callback(host.close)
            return host.start()

        shop, site = computer("Shop"), computer("Site")
        b = Browser(*browser)
        stack.callback(b.close)
        b.set_up(ports["origin"], tmp, language, theme)
        b.pair(shop, "manual" if theme == "light" else "link")
        b.wait("document.querySelectorAll('nav .online').length === 1")
        b.pair(site, "camera")
        b.wait("document.querySelectorAll('nav .online').length === 2")
        b.call("reload")
        b.wait("document.querySelectorAll('nav .online').length === 2")
        print("  two online computers after reloading", flush=True)
        reconnect(b, theme)
        assert b.js("Object.keys(JSON.parse(localStorage.desktopPalette).colors).length") == 18
        b.click("#settings")
        assert b.js("document.querySelectorAll('#themes .sample').length") == 5
        b.click("#themes .mocha")
        assert b.js("document.documentElement.dataset.theme") == "mocha"
        b.click("#settings")
        b.click("#themes .auto")
        assert b.js("document.documentElement.dataset.theme") == ("paper" if theme == "light" else "graphite")
        b.click("#settings")
        b.click("#themes .desktop")
        chrome = "document.documentElement.style.getPropertyValue('--chrome')"
        b.wait(chrome + "==='#112233ff'")
        next_base = "graphite" if theme == "light" else "paper"
        b.palette(shop, "appearance", next_base, "#112233ff")
        b.palette(shop, "palette", next_base, "#223344ff")
        b.click("[data-tab=threads]")
        for name, colour in [("Site", "#445566ff"), ("Shop", "#223344ff")]:
            b.choose(name + ", Website review")
            b.wait(chrome + "===" + json.dumps(colour))
            b.wait("!document.querySelector('#usage').disabled && !!document.querySelector('article .text')")
            b.click("#usage")
            b.wait("!!document.querySelector('#usageDetails')")
            data = b.js("document.querySelector('#usageDetails').innerText")
            assert "codex" in data and "claude" in data and "2126" in data
            reason = "Войдите в аккаунт на компьютере" if language == "ru-RU" else "Sign in on the computer"
            assert (reason in data, "93%" in data) == (name == "Site", name == "Shop")
            b.click("#sheet .heading button")
            b.back()
        assert b.js("JSON.parse(localStorage.desktopPalette).colors.chrome") == "#223344ff"
        b.click("[data-tab=feed]")
        print("  distinct limits and live desktop colours for both computers", flush=True)
        b.click("#settings")
        b.choose("Paper" if theme == "light" else "Graphite")
        browse(b)
        conversation(b, shop, tmp, language)
        compose(b, shop, site)
        discovery(b, shop, site, language)
        running_step(b, shop, language, theme)
        history(b, shop)
        if (mobile / "gallery.js").exists():
            gallery(b, shop, mobile)
        forget(b, shop, site)
        legacy(b, mobile, tmp, shop, site, language, theme)


def reconnect(b, theme):
    hidden = theme == "dark"
    b.js("window.testReconnect(" + json.dumps(hidden) + ")")
    b.wait("document.querySelectorAll('nav .online').length === 1 && !!document.querySelector('nav .offline')")
    b.wait("window.retries.delays.length === 5 && document.querySelectorAll('nav .online').length === 2")
    expected = [2000, 4000, 8000] + ([16000, 30000] if hidden else [10000, 10000])
    assert b.js("window.retries") == {"deadlines": 4, "delays": expected}
    print("  stalled desktop, reconnect deadlines and retry delays", flush=True)


def legacy(b, mobile, tmp, shop, site, language, theme):
    """Keep legacy keys in disposable profiles and out of argv and logs."""
    connecting = "Подключаюсь…" if language == "ru-RU" else "Connecting…"
    wrong = "Проверьте ключ доступа" if language == "ru-RU" else "Check the access key"

    def login(key):
        assert b.js(f"""(() => {{const field = document.querySelector('#key');
            field.value = {json.dumps(key)};
            document.addEventListener('submit', () => {{
                window.signingIn = document.querySelector('#status').textContent;
            }}, {{once:true}}); return field.type === 'password'}})()""")
        b.click("#login button[type=submit]")
        assert b.js("window.signingIn") == connecting

    def pair(key):
        b.click("nav button.pair")
        b.wait("!!document.querySelector('#sheet[open] form input')")
        assert b.js(f"""(() => {{const input = document.querySelector('#sheet form input');
            input.value = {json.dumps(key)}; return input.type === 'password'}})()""")
        b.click("#sheet form button")

    def also(key):
        # A second phone signed in with the same key gets its own projection.
        assert b.js(f"""new Promise(resolve => {{
            const ws = new WebSocket(location.origin.replace(/^http/, 'ws') + '/socket');
            ws.onopen = () => ws.send({json.dumps(key)});
            ws.onclose = () => resolve(false);
            ws.onmessage = event => {{
                const ready = JSON.parse(event.data).find(row => row.id === 0 && row.ok);
                if (ready) {{ resolve(ready.data.length > 0); ws.close(); }}
            }};
        }})""")

    with ExitStack() as stack:
        def connector(host):
            path = host.home / "engine/phone-access.txt"
            process = sp.Popen([host.test, "phone_in_a_disposable_preview", "--ignored"],
                               env=dict(host.test_env, HERDR_PHONE_LEGACY="yes"),
                               cwd=host.cwd, stdout=sp.DEVNULL, stdin=sp.DEVNULL)
            stack.callback(end, process)
            until("legacy access file", path.is_file)
            return process, path.read_text().splitlines()[1]

        one, a = connector(shop)
        _, second = connector(site)
        login(a)
        b.wait("document.querySelectorAll('nav .online').length === 1")
        also(a)
        pair(second)
        b.wait("document.querySelectorAll('nav .online').length === 2")
        pair(second)
        b.wait("document.querySelector('#title').textContent === 'Site'")
        b.back()
        assert b.js("JSON.parse(localStorage.computers).length") == 2
        end(one)
        b.wait("document.querySelectorAll('nav .online').length === 1 && !!document.querySelector('nav .offline')")
        _, again = connector(shop)
        assert again == a
        pair(a)
        b.wait("document.querySelectorAll('nav .online').length === 2")
        assert b.js("JSON.parse(localStorage.computers).length") == 2
        b.click("#settings")
        b.click("#logout")
        b.wait("document.querySelector('#login')?.hidden === false")
        print("  two legacy routes, second phone, duplicate key and reconnect", flush=True)

        path = tmp / "preview.txt"
        preview = sp.Popen([shop.engine, "phone", "legacy", "preview", mobile, "--port", "0"],
                           env=dict(shop.env, KIT_ACCESS_FILE=path), cwd=shop.cwd,
                           stdout=sp.DEVNULL, stdin=sp.DEVNULL)
        stack.callback(end, preview)
        until("preview key", path.is_file)
        origin, key = path.read_text().splitlines()
        b.call("open", origin)
        b.wait("!!document.querySelector('#login .scan')")
        b.call("set", "media", theme, "reduced-motion")
        b.touch_targets("#settings,#login button", 4)
        b.click("#login .scan")
        b.wait("document.querySelector('#scanner[open] video')?.hidden === true")
        b.touch_targets("#scanner button")
        b.click("#scanner button")
        b.click("#settings")
        b.touch_targets("#close,#themes button", 5)
        b.click("#close")
        assert b.js("navigator.serviceWorker.ready.then(worker => !!worker.active)")
        login(second)
        b.wait("document.querySelector('#error').textContent === " + json.dumps(wrong))
        login(key)
        b.wait("document.querySelectorAll('nav .online').length === 1")
        also(key)
        b.click("[data-tab=threads]")
        b.wait("!!document.querySelector('nav .thread')")
        b.touch_targets("header button,#dock button,#filters button", 7)
        b.touch_targets("nav button", 1)
        b.choose("Herdr Native, Website review")
        b.wait("!!document.querySelector('article .text')")
        assert b.js("""(() => {
            const buttons = [...document.querySelectorAll('#metrics button, article button.copy')];
            return buttons.some(b => b.classList.contains('copy')) &&
                buttons.every(b => {
                    const box = b.getBoundingClientRect();
                    const css = getComputedStyle(b);
                    return parseFloat(css.minHeight) >= 36 && parseFloat(css.minWidth) >= 36 &&
                        (!box.height || (box.height >= 36 && box.width >= 36));
                });
        })()""")
        b.back()
        print("  Native preview, rejected key, sign-in, chat and 36 px touch targets", flush=True)
        preview_gallery(b, shop, mobile)


def preview_gallery(b, shop, mobile):
    for source, target in [("192.png", "menu.png"), ("512.png", "card.png")]:
        shutil.copyfile(mobile / source, shop.cwd / target)
    chat = shop.kit("new", "--project", shop.cwd, "--agent", "claude",
                    "--title", "Frame sizes", "![Menu](menu.png)\n\n[Card](card.png)").split()[0]
    until("picture", lambda: f"{chat}  claude  done" in shop.kit("threads"))
    b.open_finished("Herdr Native, Frame sizes")
    b.wait("document.querySelectorAll('article .snapshot img').length === 2")
    b.touch_targets("header button,#actions button,#metrics button", 7)
    b.touch_targets("article .snapshot", 2)
    b.click("#photos")
    b.wait("!!document.querySelector('#gallery[open] .snapshot img')")
    b.touch_targets("#gallery button", 3)
    b.click("#gallery .snapshot")
    b.wait("!!document.querySelector('#photo[open] [download][href]')")
    b.touch_targets("#photo button,#photo a", 7)
    b.click("#photo .heading button[data-icon=close]")
    b.click("#gallery .heading button")
    b.click("#model")
    b.wait("!!document.querySelector('#sheet[open]')")
    b.touch_targets("#sheet .heading button,#choices button", 2)
    b.click("#sheet .heading button")
    b.back()
    print("  Native preview controls, gallery and motion at 320, 390, 667 and 844 px", flush=True)


def browse(b):
    def size(n):
        b.wait(f"document.querySelectorAll('nav .thread').length === {n}")

    size(2)
    assert b.js("document.querySelectorAll('nav .blocked').length") == 2
    assert b.js("document.querySelector('nav .thread').nextElementSibling.matches('.thread')")
    assert b.js("document.querySelectorAll('nav .machine .online').length") == 2
    b.click("[data-tab=activity]")
    size(2)
    b.click("[data-tab=threads]")
    size(6)
    assert b.js("""[...document.querySelectorAll('nav .thread')].every(row =>
        row.querySelector('b[class^=h]')?.innerText && row.querySelector('time')?.innerText &&
        row.querySelector('.meta svg') && row.querySelector('strong')?.innerText &&
        row.querySelector('.preview')?.innerText && /claude|codex/.test(row.querySelector('.meta').innerText))""")
    b.click("#filters button:nth-child(2)")
    size(0)
    b.click("#filters button:first-child")
    for query, n in [("codex", 2), ("Delivery schedule", 2), ("check the price", 2),
                     ("Shop claude shop", 2), ("Site claude shop", 2)]:
        b.fill("#search", query)
        actual = b.js("document.querySelectorAll('nav .thread').length")
        assert actual == n, (query, n, actual)
    b.fill("#search", "")
    b.click("#filters button:nth-child(3)")
    size(2)
    b.choose("Shop, Confirm delivery")
    b.wait("document.querySelector('#ask p')?.textContent.includes('rm x')")
    expected="Запретить" if b.js("navigator.language") == "ru-RU" else "Deny"
    assert b.js("document.querySelector('#ask button:last-child').textContent") == expected
    assert b.js("document.querySelector('#compose .primary').hidden")
    b.click("#ask button:last-child")
    b.wait("document.querySelector('article').textContent.includes('Done: ask')")
    b.back()
    size(1)
    assert b.js("document.querySelector('#filters [aria-pressed=true]') === document.querySelector('#filters button:nth-child(3)')")
    assert "Site, Confirm delivery" in b.snap()
    b.click("[data-tab=projects]")
    size(6)
    assert b.js("document.querySelectorAll('nav .project').length") == 4
    b.click("nav .project:first-child")
    assert b.js("document.querySelectorAll('nav .thread').length") < 6
    b.fill("#search", "delive")
    size(4)
    assert b.js("!document.querySelector('nav .project[aria-expanded=false]')")
    b.choose("Shop, Delivery schedule")
    b.wait("!!document.querySelector('article .work')")
    b.call("back")
    b.wait("!document.querySelector('#home').hidden")
    assert b.js("document.querySelector('#search').value") == "delive"
    b.fill("#search", "")
    b.click("nav .project[aria-expanded=false]")
    size(6)
    print("  tabs, filters, folds, search, history and separate approvals", flush=True)


def conversation(b, shop, tmp, language):
    b.choose("Shop, Delivery schedule")
    b.wait("document.querySelectorAll('article .activity').length === 3")
    continuous = b.js("!!document.querySelector('#jump')")
    if continuous:
        assert b.js("document.querySelector('button.work').ariaExpanded === 'true'")
    else:
        assert b.js("document.querySelectorAll('article .work[open] .activity').length === 3")
    b.click("article > :has(button.work) + * .activity summary" if continuous else "article .activity:first-of-type summary")
    b.wait("document.querySelector('.activity[open]')?.innerText.includes('file0')")
    assert b.js("document.querySelector('.activity[open]').innerText.includes('ls 0')")
    b.click("button.work" if continuous else ".work > summary")
    if continuous:
        b.wait("document.querySelector('button.work').ariaExpanded === 'false' && !document.querySelector('.activity')")
    else:
        assert b.js("!document.querySelector('.work').open")
    assert b.js("document.querySelector('article').innerText.includes('Done: steps')")
    b.js("window.rejectCopy=true")
    b.click(".copy")
    b.wait("!!document.querySelector('#error').textContent")
    assert b.js("document.querySelector('#error').textContent") in ("Copy failed", "Не удалось скопировать")
    b.js("window.rejectCopy=false")
    b.click(".copy")
    b.wait("window.copied === 'Done: steps'")
    assert b.js("document.querySelector('.copy').ariaLabel") in ("Copied", "Скопировано")
    assert b.js("document.querySelector('#usage .error')?.innerText.includes('9%')")
    b.click("#usage")
    b.wait("!!document.querySelector('#usageDetails')")
    assert b.js("document.querySelector('#usageDetails').innerText.replace(/\\s|,/g,'').includes('200000')")
    b.click("#sheet .heading button")

    b.click("#model")
    b.wait("document.querySelectorAll('#options [role=group]').length===2")
    assert len(b.js("document.querySelector('#options small:last-child').innerText")) > 18
    for where in ("first-of-type", "last-of-type"):
        key = f"#options [role=group]:{where} button:last-child"
        b.click(key)
        b.wait(f"document.querySelector('{key}').getAttribute('aria-pressed')==='true' && !document.querySelector('#model').disabled")
    assert b.js("document.querySelectorAll('#model svg').length===2 && !!document.querySelector('#model small')")
    b.fill("#choices input[type=search]", "small")
    b.click("#models button")
    b.wait("document.querySelector('#model').textContent.includes('Small') && !document.querySelector('#model').disabled")
    assert b.js("document.querySelectorAll('#model svg').length===1 && !document.querySelector('#model small')")
    b.click("#model")
    b.fill("#choices input[type=search]", "big")
    b.wait("document.querySelectorAll('#models button').length===1")
    b.click("#models button")
    b.wait("document.querySelector('#model').textContent.includes('Big') && !document.querySelector('#model').disabled")
    b.click("#access")
    b.choose("Только план" if language.startswith("ru") else "Plan only")
    b.wait("!document.querySelector('#access').disabled")
    assert b.js("document.querySelector('#access').textContent") in ("Только план", "Plan only")
    b.fill("textarea", "delivery instructions")
    assert b.js("document.querySelector('textarea').maxLength") == 120000
    bad = tmp / "empty.dat"
    bad.touch()
    b.call("upload", "#upload", bad)
    b.wait("!document.querySelector('#file button') && !!document.querySelector('#error').textContent")
    attachment = tmp / "sample.dat"
    attachment.write_bytes(b"order " * 180000)
    b.call("upload", "#upload", attachment)
    b.wait("document.querySelector('#file button')?.textContent.includes('sample.dat')")
    b.click("#file button")
    b.wait("!document.querySelector('#file button')")
    assert b.js("document.querySelector('textarea').value") == "delivery instructions"
    b.call("upload", "#upload", attachment)
    b.wait("document.querySelector('#file button')?.textContent.includes('sample.dat')")
    b.back()
    b.choose("Site, Delivery schedule")
    b.wait("!!document.querySelector('article .work')")
    assert b.js("!document.querySelector('textarea').value && !document.querySelector('#file button')")
    b.back()
    b.choose("Shop, Delivery schedule")
    b.wait("!!document.querySelector('#file button') && !document.querySelector('#compose .primary').disabled")
    assert b.js("document.querySelector('textarea').value") == "delivery instructions"
    b.js("window.partSizes=[]")
    b.click("#compose .primary")
    b.wait("!!document.querySelector('article .empty') && !!document.querySelector('#error').textContent")
    assert b.js("window.progress.includes('97%') && window.locked")
    assert not list((shop.home / "engine").rglob("*sample.dat"))
    b.wait("!document.querySelector('#compose .primary').disabled && !!document.querySelector('article .work')")
    assert b.js("document.querySelector('textarea').value") == "delivery instructions"
    assert b.js("document.querySelector('#file button').textContent.includes('sample.dat')")
    b.click("#compose .primary")
    b.wait("!document.querySelector('#file button') && !document.querySelector('textarea').value")
    assert b.js("window.partSizes") == [1048576,31424] * 2
    b.wait("document.querySelector('article').textContent.includes('Done: delivery instructions')")
    pasted = list((shop.home / "engine").rglob("*sample.dat"))
    assert len(pasted) == 1 and pasted[0].parent.name == "pasted"
    assert attachment.read_bytes() == pasted[0].read_bytes()
    print("  tool results, copy, model, access, context, drafts, interrupted upload and retry", flush=True)


def compose(b, shop, site):
    b.click("#create")
    b.wait("!document.querySelector('article').textContent && !document.querySelector('#model').disabled")
    assert "Big" in b.js("document.querySelector('#model').textContent")
    b.fill("textarea", "question")
    b.click("#compose .primary")
    b.wait("document.querySelectorAll('#ask input[type=radio]').length===2")
    b.click("#ask input[value=red]")
    b.click("#ask .primary")
    b.wait("!!document.querySelector('#error').textContent")
    b.click("#ask input[value=Monday]")
    b.click("#ask input[value=Tuesday]")
    assert b.js("document.querySelectorAll('#ask input[type=checkbox]:checked').length") == 2
    b.fill("#ask fieldset:last-of-type input:not([type])", "London")
    b.click("#ask .primary")
    b.wait("document.querySelector('article').textContent.includes('Done: question')")
    b.fill("textarea", "count 700 every 45")
    b.click("#compose .primary")
    b.wait("!document.querySelector('#stop').hidden && !document.querySelector('textarea').readOnly")
    b.fill("textarea", "next in queue")
    b.click("#compose .primary")
    b.wait("document.querySelector('article .queue')?.textContent.includes('next in queue')")
    b.click("#stop")
    b.wait("document.querySelector('#stop').hidden")
    # New from a thread puts the original conversation one tap back.
    b.click("#back")
    b.wait("document.querySelector('article').textContent.includes('Done: delivery instructions')")
    b.back()
    b.click("#start")
    b.choose("Site · site")
    b.wait("!document.querySelector('#model').disabled && !document.querySelector('article').textContent")
    b.fill("textarea", "new site order")
    b.click("#compose .primary")
    b.wait("document.querySelector('article').textContent.includes('Done: new site order')")
    assert "new site order" in site.kit("threads")
    assert "new site order" not in shop.kit("threads")
    b.back()
    print("  create, question, queue, stop and send to the chosen computer", flush=True)


def discovery(b, shop, site, language):
    """Two independent ACP agents offer a late list and no list respectively."""
    b.click("[data-tab=threads]")
    loading = "Загружаю…" if language == "ru-RU" else "Loading…"
    empty = ("Агент не передал список моделей" if language == "ru-RU"
             else "The agent has not provided a list of models")
    for host, name in [(shop, "Shop"), (site, "Site")]:
        agents = host.home / "agents"
        fixture = agents / "no-models"
        hold = agents / "hold-catalogue"
        probes = agents / "probes"
        fixture.touch()
        try:
            chat = host.kit("new", "--project", host.cwd, "--agent", "cursor",
                            "--title", "Catalogue", "delivery").split()[0]
            until("ACP answer", lambda: f"{chat}  cursor  done" in host.kit("threads"))
            b.choose(name + ", Catalogue")
            b.wait("document.querySelector('article').textContent.includes('Done: delivery')")
            if host is shop:
                # The conversation had no models. Now let its helper offer some.
                fixture.unlink()
            hold.touch()
            assert not probes.exists() or "cursor" not in probes.read_text().splitlines()
            b.click("#model")
            until("independent ACP probe",
                  lambda: probes.exists() and "cursor" in probes.read_text().splitlines())
            assert b.js("document.querySelector('#models').innerText") == loading
            hold.unlink()
            if host is shop:
                b.wait("document.querySelectorAll('#models button').length===2")
                assert "Small" in b.js("document.querySelector('#models').innerText")
            else:
                b.wait("document.querySelector('#models').innerText===" + json.dumps(empty))
            b.click("#sheet .heading button")
            host.kit("close", "--confirmed", chat)
            b.wait("!document.querySelector('#home').hidden")
        finally:
            hold.unlink(missing_ok=True)
            fixture.unlink(missing_ok=True)
    print("  waiting for a delayed or empty ACP model catalogue", flush=True)


def running_step(b, shop, language, theme):
    gate = shop.home / "agents/hold-step"
    gate.touch()
    try:
        chat = shop.kit("new", "--project", shop.cwd, "--agent", "codex",
                        "--title", "Delivery check", "hold-step count 32 every 40").split()[0]
        b.choose("Shop, Delivery check")
        b.wait("!!document.querySelector('.activity .running svg')")
        activity = "document.querySelector('.activity .running svg')"
        assert b.js(f"getComputedStyle({activity}).animationName") == "none"
        b.call("set", "media", theme)
        b.wait(f"getComputedStyle({activity}).animationName === 'activity'")
        b.click(".activity .running")
        b.wait("document.querySelector('.activity[open]')?.innerText.includes('ls missing')")
        before = b.js("document.querySelector('.activity[open]').dataset.step")
        gate.unlink()
        # Kit 0.23.2 shows a small note on this step. The group and the
        # subsequent successful reply must not acquire an error counter.
        b.wait("!!document.querySelector('.activity[open] summary .note')")
        expected = "ошибка" if language == "ru-RU" else "failed"
        b.wait("document.querySelector('article').textContent.includes('Done: hold-step')")
        try:
            for width, height in [(320, 568), (390, 844), (667, 375), (844, 390)]:
                b.call("set", "viewport", str(width), str(height))
                b.wait("!!document.querySelector('.activity[open] summary .note')")
                assert b.js("""(() => {
                    const row = document.querySelector('.activity[open]');
                    const note = row.querySelector('summary .note');
                    const group = document.querySelector('button.work');
                    const style = getComputedStyle(note);
                    return [row.dataset.step, note.textContent, style.fontSize,
                        style.color === getComputedStyle(group).color,
                        note.offsetWidth >= note.scrollWidth,
                        note.getBoundingClientRect().right <= innerWidth,
                        !document.querySelector('.activity .bad, .activity .error, .work .error, .work .note')];
                })()""") == [before, expected, "12px", True, True, True, True], (width, height)
        finally:
            b.call("set", "viewport", "390", "844")
            b.snap()
        b.click("button.work")
        b.wait("document.querySelector('button.work').ariaExpanded === 'false'")
        assert b.js("""!document.querySelector('.activity, .work .error, .work .note') &&
            document.querySelector('article').innerText.includes('Done: hold-step')""")
        b.click("button.work")
        b.wait("!!document.querySelector('.activity[open] summary .note')")
        assert b.js("document.querySelector('.activity[open]').dataset.step") == before
        shop.kit("close", "--confirmed", chat)
        b.wait("!document.querySelector('#home').hidden")
        print("  failed step stays open with a muted note, no group counter at four viewport sizes", flush=True)
    finally:
        b.call("set", "media", theme, "reduced-motion")
        gate.unlink(missing_ok=True)


def forget(b, shop, site):
    b.click("[data-tab=feed]")
    b.choose("Shop macOS" if sys.platform == "darwin" else "Shop Linux")
    b.click("#settings")
    b.wait("!!document.querySelector('#sheet[open] input')")
    assert b.js("document.querySelector('#choices input').maxLength") == 48
    b.fill("#choices input", "Store")
    b.click("#choices button:not(.failed)")
    b.wait("document.querySelector('#title').textContent==='Store'")
    assert shop.current()["name"] == "Shop"
    b.back()
    shop.command("exit")
    shop.controller.wait(5)
    b.wait("document.querySelectorAll('nav .online').length===1 && !!document.querySelector('nav .offline')")
    b.click("nav .machine:has(.offline)")
    assert b.js("document.querySelector('#start').disabled")
    b.click("#settings")
    b.call("click", "#choices button.failed")
    b.call("dialog", "accept")
    b.wait("document.querySelectorAll('nav .machine').length===1")
    assert "Site" in b.snap() and "Store" not in b.snap()
    assert any(d["connected"] for d in site.current()["devices"])
    b.click("#settings")
    b.click("#logout")
    b.wait("document.querySelector('#login')?.hidden===false")
    assert b.js("['key','computers','desktopPalette'].every(k => !localStorage.getItem(k))")
    print("  local name, offline host, forget one, then sign out", flush=True)


def scroll_history(b):
    # In 0.21 the middle of a chat can be read independently. A page
    # arriving above an answer must leave that answer at the same pixel.
    b.wait("!document.querySelector('#earlier').hidden && document.querySelector('article').textContent.includes('steps 51')")
    assert b.js("0 < document.querySelectorAll('article .user').length && document.querySelectorAll('article .user').length < 24")
    assert b.js("parseInt(document.querySelector('#above').style.height) > 0")
    previous = b.js("""new Promise(resolve => {
        const pane=document.querySelector('main');
        pane.scrollTop=0;
        function mounted() {
            const row=[...document.querySelectorAll('article .text')].find(t=>t.textContent.includes('steps 28'));
            if (row) resolve(row.getBoundingClientRect().top);
            else requestAnimationFrame(mounted);
        }
        requestAnimationFrame(mounted);
    })""")
    b.wait("document.querySelector('main').scrollTop > 1000 && !document.querySelector('#jump').hidden")
    y = b.js("[...document.querySelectorAll('article .text')].find(t=>t.textContent.includes('steps 28')).getBoundingClientRect().top")
    assert abs(y - previous) <= 2, (previous, y)
    assert b.js("!document.querySelector('#earlier').hidden")
    b.js("document.querySelector('main').scrollTop=0")
    b.wait("document.querySelector('#earlier').hidden && document.querySelector('article').textContent.includes('steps 00')")
    b.js("document.querySelector('main').scrollTop=0")
    b.wait("!!document.querySelector('article .activity summary')")
    step = b.js("CSS.escape(document.querySelector('article .activity').parentNode.dataset.id)")
    b.click(f'article [data-id="{step}"] .activity summary')
    b.wait("!!document.querySelector('.activity[open]')")
    y = b.js("document.querySelector('.activity[open]').getBoundingClientRect().top")
    b.back()
    b.open_finished("Shop, Long supplies")
    b.wait("!document.querySelector('#later').hidden && !!document.querySelector('article .activity[open]')")
    assert abs(b.js("document.querySelector('.activity[open]').getBoundingClientRect().top") - y) <= 2
    print("  windowed history, two older pages, restored row and open step", flush=True)


def catch_up(b, top):
    b.wait("!!document.querySelector('#latest').textContent && !document.querySelector('#jump').hidden")
    assert b.js("!document.querySelector('article .text pre') && !!document.querySelector('article .activity[open]')")
    assert abs(b.js("document.querySelector('main').scrollTop") - top) <= 2
    b.js("const m=document.querySelector('main');m.scrollTop=m.scrollHeight")
    b.wait("document.querySelector('#later').hidden && !document.querySelector('#jump').hidden")
    assert b.js("!document.querySelector('article .text pre')")
    b.click("#latest")
    b.wait("document.querySelector('#jump').hidden && !!document.querySelector('article .text pre')")
    assert b.js("!document.querySelector('article .activity[open]')")
    print("  live reply while reading, joining the tail and jumping to the last answer", flush=True)


def history(b, shop):
    chat = shop.kit("new", "--project", shop.cwd, "--agent", "claude",
                    "--title", "Long supplies", "steps 00").split()[0]

    def done():
        until("finished message", lambda: f"{chat}  claude  done" in shop.kit("threads"))

    done()
    continuous = b.js("!!document.querySelector('#jump')")
    for i in range(1, 52 if continuous else 26):
        shop.kit("send", "--confirmed", chat, f"steps {i:02}")
        done()
    b.open_finished("Shop, Long supplies")
    if continuous:
        scroll_history(b)
    else:
        b.wait("!document.querySelector('#more').hidden")
        assert b.js("document.querySelectorAll('article .user').length") == 24
        assert b.js("!document.querySelector('article').textContent.includes('steps 00')")
        b.js("document.querySelector('main').scrollTop=0")
        previous = b.js("document.querySelector('article .text').getBoundingClientRect().top")
        b.click("#more")
        b.wait("document.querySelector('#more').hidden && document.querySelector('article').textContent.includes('steps 00')")
        y = b.js("document.querySelectorAll('article .text')[2].getBoundingClientRect().top")
        assert abs(y - previous) <= 2, (previous, y)
        b.click("article .work:nth-of-type(3) .activity:first-of-type summary")
    top = b.js("document.querySelector('main').scrollTop")
    wide = "coat" * 60
    body = ("order\n\n# Shop\n\n1. **One** with " + chr(96) + "tag" + chr(96) +
            "\n\n> Body\n\nA|B\n---|---\n1|" + wide +
            "\n\n[shop](https://shop.example) [local](/no) <img src=x>\n\n~~~txt\n" + wide)
    shop.kit("send", "--confirmed", chat, body)
    done()
    if continuous:
        catch_up(b, top)
    else:
        b.wait("!!document.querySelector('article .text pre code')")
        assert abs(b.js("document.querySelector('main').scrollTop") - top) <= 2
        assert b.js("!!document.querySelector('article .activity[open]')")
    assert b.js("['h1','ol','strong','blockquote','table','pre','code'].every(s=> document.querySelector('article .text '+s))")
    assert b.js("!document.querySelector('article img') && document.querySelectorAll('article a[target=_blank]').length === 1")
    assert b.js("['table','pre'].every(s=>{const e=document.querySelector('article .text '+s);e.scrollLeft=40;return e.scrollLeft>0})")
    assert b.js("document.querySelector('main').scrollWidth<=document.querySelector('main').clientWidth")
    b.click("article > :has(.text pre) .copy" if continuous else "article .copy:last-child")
    assert b.js("window.copied") == "Done: " + body
    shop.kit("close", "--confirmed", chat)
    b.wait("!document.querySelector('#home').hidden")
    assert "Long supplies" not in b.snap()
    print("  earlier messages, reading position, rich text, original copy and remote close", flush=True)


def gallery(b, shop, mobile):
    # The companion supplies both PNG fixtures. Nothing comes from the network.
    first = shop.cwd / "front page.png"
    other = shop.cwd / "checkout.png"
    first.write_bytes((mobile / "192.png").read_bytes())
    original = (mobile / "512.png").read_bytes() + bytes(1024 * 1024)
    other.write_bytes(original)
    body = ("![Cover](front%20page.png)\n\n[Checkout](checkout.png) "
            "![online](https://shop.example/online.png)\n\n`[sample](not-here.png)`")
    chat = shop.kit("new", "--project", shop.cwd, "--agent", "claude",
                    "--title", "Catalogue pictures", body).split()[0]
    until("picture message", lambda: f"{chat}  claude  done" in shop.kit("threads"))
    b.open_finished("Shop, Catalogue pictures")
    b.wait("document.querySelectorAll('article .snapshot img').length===2")
    assert b.js("document.querySelectorAll('article .user .snapshot').length") == 0
    assert b.js("document.querySelectorAll('article .text a[data-local]').length") == 1
    assert b.js("""[...document.querySelectorAll('article img')].every(img =>
        img.currentSrc.startsWith('blob:') && img.naturalWidth)""")
    b.click("article a[data-local]")
    b.wait("!!document.querySelector('#photo[open] [download][href]')")
    assert b.js("document.querySelector('#photo-title').textContent") == "checkout.png"
    assert b.js("document.querySelector('#photo [download]').download") == "checkout.png"
    assert b.js("window.pictureSizes.get(document.querySelector('#photo a').href)") == len(original)
    position = b.js("document.querySelector('#photo #position, #photo .bar span').textContent")
    # As of 0.18 the article follows reading order. Gallery tiles
    # continue to put the most recent image first.
    in_order = b.js("!!document.querySelector('#fit')")
    assert position == ("2 / 2" if in_order else "1 / 2"), repr(position)
    b.click("#photo [data-icon=back]" if in_order else "#photo [data-icon=next]")
    b.wait("document.querySelector('#photo [download][href]')?.download==='front page.png'")
    assert b.js("document.querySelector('#photo .stage img').naturalWidth") == 192
    b.click("#photo [data-icon=next]" if in_order else "#photo [data-icon=back]")
    b.wait("document.querySelector('#photo [download][href]')?.download==='checkout.png'")
    if in_order:
        zoom(b, len(original))
    else:
        swipe(b)
    b.click("#photo .heading button")
    b.wait("!document.querySelector('#photo a').hasAttribute('href')")
    b.click("#photos")
    b.wait("document.querySelectorAll('#gallery[open] .snapshot img').length===2")
    b.click("#gallery .snapshot:last-child")
    b.wait("document.querySelector('#photo img')?.naturalWidth===192")
    if in_order:
        assert b.js("document.querySelector('#position').textContent") == "2 / 2"
        b.click("#photo [data-icon=back]")
        b.wait("document.querySelector('#photo [download][href]')?.download==='checkout.png'")
    b.click("#photo .heading button")
    b.click("#gallery .heading button")
    # Losing a file after seeing its preview is recoverable in the chat.
    other.unlink()
    b.click("article a[data-local]")
    b.wait("!!document.querySelector('#photo[open] .stage button')")
    assert not b.js("document.querySelector('#photo a').hasAttribute('href')")
    b.click("#photo .heading button")
    b.fill("textarea", "paper copy")
    b.call("upload", "#upload", first)
    b.wait("!!document.querySelector('#file button')")
    b.click("#compose .primary")
    # Inspecting a linked photo can move the phone away from the end.
    # The companion fetches a preview only as it enters the viewport.
    b.wait("!!document.querySelector('article .user .snapshot') || !!document.querySelector('#jump:not([hidden])')")
    if b.js("!!document.querySelector('#jump:not([hidden])')"):
        b.click("#latest")
    b.wait("!!document.querySelector('article .user .snapshot img')")
    b.click("article .user .snapshot")
    b.wait("!!document.querySelector('#photo[open] [download][href]')")
    assert b.js("document.querySelector('#photo .stage img').naturalWidth") == 192
    b.click("#photo .heading button")
    b.back()
    # Both valid pictures now predate the first page. The gallery must
    # explicitly ask the engine to read the earlier history.
    for i in range(25):
        shop.kit("send", "--confirmed", chat, f"steps {i:02}")
        until("finished message", lambda: f"{chat}  claude  done" in shop.kit("threads"))
    b.open_finished("Shop, Catalogue pictures")
    b.wait("!document.querySelector('#earlier, #more').hidden")
    assert b.js("!document.querySelector('article .snapshot')")
    b.click("#photos")
    b.wait("document.querySelectorAll('#gallery[open] .snapshot img').length===2")
    b.click("#gallery .snapshot:first-child")
    b.wait("!!document.querySelector('#photo[open] [download][href]')")
    shop.kit("close", "--confirmed", chat)
    b.wait("!document.querySelector('#home').hidden && !document.querySelector('#photo[open]')")
    assert b.js("!document.querySelector('#photo a').hasAttribute('href')")
    b.wait("window.pictureSizes.size===0")
    print("  inline photos, gallery, multipart originals, lost file and attachment", flush=True)

def swipe(b):
    # Synthetic phone input through the original touch handlers.
    for dx, name in [(-90, "front page.png"), (90, "checkout.png")]:
        b.js(f"""(() => {{
            const stage = document.querySelector('#photo .stage');
            const finger = clientX => new Touch({{identifier: 1, target: stage, clientX, clientY: 210}});
            stage.dispatchEvent(new TouchEvent('touchstart', {{touches: [finger(155)]}}));
            stage.dispatchEvent(new TouchEvent('touchend', {{changedTouches: [finger(155+({dx}))]}}));
        }})()""")
        b.wait("document.querySelector('#photo [download][href]')?.download===" + json.dumps(name))


def zoom(b, size):
    def drag(dx):
        b.call("mouse", "move", "195", "385")
        b.call("mouse", "down")
        try:
            b.call("mouse", "move", str(195 + dx), "385", "--steps", "4")
        finally:
            b.call("mouse", "up")
        b.snap()

    percent = "document.querySelector('#fit').textContent"
    b.wait(percent + "==='100%'")
    b.click("#photo [data-icon=copy]")
    b.wait("!!window.copiedImage")
    assert b.js("window.copiedImage") == ["image/png", 512, 512]
    b.click("#photo [data-icon=share]")
    b.wait("!!window.sharedImage")
    assert b.js("window.sharedImage") == ["checkout.png", "image/png", size]
    b.click("#photo [data-icon=plus]")
    b.wait(percent + "==='150%'")
    transform = "getComputedStyle(document.querySelector('#photo .stage img')).transform"
    before = b.js(transform)
    drag(-90)
    assert b.js(transform) != before
    assert b.js("document.querySelector('#photo-title').textContent") == "checkout.png"
    b.click("#photo [data-icon=minus]")
    b.wait(percent + "==='100%'")
    # The viewer recognises two pointer sequences, not a dblclick event.
    b.call("mouse", "move", "195", "385")
    b.call("batch", "--bail", script=json.dumps([["mouse", button]
        for button in ("down", "up", "down", "up")]))
    b.wait(percent + "==='250%'")
    b.click("#fit")
    b.wait(percent + "==='100%'")
    b.call("mouse", "move", "195", "385")
    b.call("mouse", "wheel", "-100", "0")
    b.wait("parseInt(" + percent + ") > 100")
    b.click("#fit")
    b.wait(percent + "==='100%'")
    for dx, name in [(90, "front page.png"), (-90, "checkout.png")]:
        drag(dx)
        b.wait("document.querySelector('#photo [download][href]')?.download===" + json.dumps(name))
        assert b.js(percent) == "100%"
    print("  zoom, pan, swipes and original image copy and share", flush=True)
