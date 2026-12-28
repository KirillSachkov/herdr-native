// An isolated Unix socket records attempts to reach an engine. No agent
// or profile from outside this disposable directory takes part.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir, mkdtemp, readFile, realpath, rm, stat, writeFile } from "node:fs/promises";
import { get } from "node:http";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";
import { checkCache } from "./cache.mjs";

const { WebSocket } = createRequire(process.env.HERDR_PHONE_MODULE)("ws");

test("preview serves only its companion and authenticates before reaching the engine", { timeout: 8000 }, async t => {
  const root = await realpath(await mkdtemp("/tmp/hn-preview."));
  const access = join(root, "preview.txt");
  await mkdir(join(root, "run"), { mode: 0o700 });
  await writeFile(join(root, "engine.lock"), "");
  let connections = 0;
  const engine = createServer(socket => {
    ++connections;
    socket.destroy();
  });
  const children = [];
  t.after(async () => {
    for (const { child, exit } of children) {
      if (child.exitCode === null) child.kill();
      await exit;
    }
    await new Promise(resolve => engine.close(resolve));
    await rm(root, { force: true, recursive: true });
  });
  engine.listen(join(root, "run", "engine"));
  await once(engine, "listening");
  function launch(writeFile) {
    const env = {
      HOME: root, HERDR_KIT_STATE: root,
      HERDR_APP_HOME: join(root, "profile"), HC_SESSION: "test-" + root.slice(-8),
    };
    if (writeFile) env.KIT_ACCESS_FILE = access;
    const mobile = dirname(process.env.HERDR_PHONE_MODULE);
    const child = spawn(process.env.HERDR_PHONE_ENGINE,
      ["phone", "legacy", "preview", mobile, "--port", "0"], {
        env, cwd: root, stdio: ["ignore", "pipe", "ignore"],
      });
    const exit = once(child, "exit");
    children.push({ child, exit });
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    return { exit, line: async () => (await lines.next()).value };
  }

  const preview = launch(true);
  assert.equal(await preview.line(), access);
  assert.equal((await stat(access)).mode & 0o777, 0o600);
  const original = await readFile(access, "utf8");
  const [origin, key] = original.trim().split("\n");
  assert.match(origin, /^http:\/\/localhost:\d+$/);
  assert.equal(key.length, 32);
  assert.notEqual((await launch(true).exit)[0], 0);
  assert.ok(original === await readFile(access, "utf8"));
  const printed = launch(false);
  assert.match(await printed.line(), /^http:\/\/localhost:\d+$/);
  const other = await printed.line();
  assert.ok(other.length === 32 && other !== key);

  const { host, port } = new URL(origin);
  async function visit(path, hostname = host) {
    const req = get({ hostname: "127.0.0.1", port, path, headers: { Host: hostname } });
    const [response] = await once(req, "response");
    const parts = [];
    for await (const part of response) parts.push(part);
    return { code: response.statusCode, headers: response.headers, body: Buffer.concat(parts) };
  }
  const page = await visit("/");
  assert.equal(page.code, 200);
  assert.equal(page.headers["content-type"], "text/html");
  assert.equal(page.headers["referrer-policy"], "no-referrer");
  assert.equal(page.headers["x-content-type-options"], "nosniff");
  const csp = page.headers["content-security-policy"].split(/;\s*/);
  for (const rule of ["default-src 'self'", "frame-ancestors 'none'", "form-action 'none'",
                      "base-uri 'none'", "connect-src 'self' ws://" + host]) {
    assert.ok(csp.includes(rule));
  }
  assert.ok(!page.body.includes(key));
  assert.equal((await visit("/", "shop.test")).code, 404);
  for (const path of ["/socket", "/unknown", "/%2e%2e/preview.txt", "/app.js?other", "/server.js"]) {
    assert.equal((await visit(path)).code, 404);
  }
  assert.ok((await visit("/jsqr.js")).body.includes("Apache License"));
  const url = "ws://127.0.0.1:" + port;
  for (const [pathname, identity, domain] of [
    ["/socket", "https://shop.test", host],
    ["/socket", origin, "shop.test"],
    ["/missing", origin, host],
  ]) {
    const peer = new WebSocket(url + pathname, { origin: identity, headers: { Host: domain } });
    assert.match((await once(peer, "error"))[0].message, /404/);
  }
  async function login(token) {
    const peer = new WebSocket(url + "/socket", { origin, headers: { Host: host } });
    await once(peer, "open");
    peer.send(token);
    return (await once(peer, "close"))[0];
  }
  assert.equal(await login("wrong"), 4001);
  assert.equal(await login(other), 4001);
  assert.equal(connections, 0);
  assert.equal(await login(key), 4010);
  assert.equal(connections, 1);
  await checkCache(visit, origin);
  assert.equal(connections, 1);
});
