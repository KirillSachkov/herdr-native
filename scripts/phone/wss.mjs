// Gateway side of scripts/test-native-phone-ssh. Only ephemeral keys and
// loopback TLS. The control socket is separate from the real mobile traffic.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { on, once } from "node:events";
import { readFileSync, readdirSync } from "node:fs";
import { get } from "node:https";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { createInterface } from "node:readline";
import { setTimeout as sleep } from "node:timers/promises";
import { deviceKeys, publicText, nonce, sessionKeys, pairingRoute, hostRoute } from "/mobile/secure.js";

assert.deepEqual(readdirSync("/sys/class/net"), ["lo"]);
const { WebSocket } = createRequire("/mobile/hub.js")("ws");
const host = "shop.example:8743";
const origin = "https://" + host;
const tls = { servername: "shop.example", ca: readFileSync("/tmp/fullchain.pem") };
const api = createServer().listen("/bridge/steps");
const [control] = await once(api, "connection");
api.close();
const replies = createInterface({ input: control })[Symbol.asyncIterator]();

async function desktop(...args) {
  control.write(JSON.stringify(args) + "\n");
  const reply = await replies.next();
  assert.ok(!reply.done, "desktop stopped early");
  return JSON.parse(reply.value);
}

function page(version = "TLSv1.3", domain = host) {
  return new Promise((resolve, reject) => {
    const req = get("https://127.0.0.1:8743/", {
      ...tls, headers: { Host: domain }, agent: false, minVersion: version, maxVersion: version,
    }, res => {
      assert.equal(res.socket.getProtocol(), version);
      res.resume();
      res.on("end", () => resolve(res.statusCode));
    });
    req.on("error", reject);
  });
}

function listens() {
  const started = [];
  for (const file of ["tcp", "tcp6"]) {
    for (const line of readFileSync("/proc/net/" + file, "utf8").trim().split("\n").slice(1)) {
      const [, address, , state] = line.trim().split(/\s+/);
      if (state !== "0A") continue;
      const [ip, port] = address.split(":");
      assert.equal(ip, "0100007F", "listener outside IPv4 loopback");
      started.push(parseInt(port, 16));
    }
  }
  return started.sort((a, b) => a - b);
}

async function until(check, timeout = 10000) {
  const deadline = Date.now() + timeout;
  do {
    if (await check()) return;
    await sleep(100);
  } while (Date.now() < deadline);
  throw Error("local gateway timed out");
}

let hub;
async function start() {
  hub = spawn("node", ["/mobile/hub.js", origin], { stdio: "inherit" });
  await until(() => listens().includes(18740));
  assert.deepEqual(listens(), [2222, 8741, 8743, 18740]);
}

async function stop() {
  const exit = once(hub, "exit");
  hub.kill();
  await exit;
  assert.deepEqual(listens(), [2222, 8743]);
}

async function open(token, from = origin) {
  const ws = new WebSocket("wss://127.0.0.1:8743/socket", {
    ...tls, headers: { Host: host }, origin: from, handshakeTimeout: 2500,
  });
  await once(ws, "open");
  const messages = on(ws, "message", { close: ["close"] });
  ws.send(token);
  return {
    ws,
    closed: once(ws, "close"),
    async read() {
      const next = await messages.next();
      return next.done ? null : next.value[0].toString();
    },
  };
}

async function checkComputer(read, name) {
  // The model list, quotas and palette may precede the initial row batch.
  for (;;) {
    const frame = await read();
    if (frame === null) return false;
    const ready = frame.find(row => row.id === 0);
    if (!ready) continue;
    assert.ok(ready.ok);
    assert.equal(ready.computer.name, name);
    assert.equal(ready.computer.platform, "linux");
    assert.ok(Array.isArray(ready.data));
    return true;
  }
}

async function login(index, device, code = "") {
  const route = code ? await pairingRoute(code) : device.route;
  const peer = await open("v2:" + route);
  const computer = JSON.parse(await peer.read());
  const address = await hostRoute(computer.key);
  if (!code) assert.ok(device.route === address);
  device.route = address;
  const phone = { key: await publicText(device.key.publicKey), nonce: nonce() };
  const keys = await sessionKeys({ privateKey: device.key.privateKey, computer, phone, origin, code });
  phone.proof = await keys.seal(JSON.stringify({ name: "iPhone" }));
  peer.ws.send(JSON.stringify(phone));
  const read = async () => JSON.parse(await keys.open(await peer.read()));
  if (code) {
    assert.deepEqual(await read(), { waiting: true });
    await desktop("approve", index, keys.pin);
  }
  assert.deepEqual(await read(), { ready: true });
  assert.ok(await checkComputer(read, ["Shop", "Site"][index]));
  return read;
}

async function palette(index, read) {
  const times = [];
  for (const [dark, chrome] of [[false, 0x112233ff], [true, 0x112233ff], [true, 0x223344ff]]) {
    const before = performance.now();
    await desktop("theme", index, dark, chrome);
    let update;
    do { [update] = await read(); } while (update.ev !== "desktop.theme");
    times.push(Math.ceil(performance.now() - before));
    assert.equal(update.data.base, dark ? "graphite" : "paper");
    assert.equal(Object.keys(update.data.colors).length, 18);
    assert.equal(update.data.colors.chrome, "#" + chrome.toString(16));
  }
  assert.ok(Math.max(...times) < 2000, "Desktop palette took two seconds or more");
  console.log("Desktop socket to WSS – initial palette, mode, colour in " + times.join(", ") + " ms");
}

async function legacy(key, name = "Legacy") {
  let phone;
  await until(async () => {
    phone = await open(key);
    if (!await checkComputer(async () => JSON.parse(await phone.read()), name)) {
      assert.equal((await phone.closed)[0], 4001);
      return false;
    }
    return true;
  });
  return phone;
}

async function verify() {
  for (const bad of ["http://shop.example", origin + "/shop"]) {
    const result = spawnSync("node", ["/mobile/hub.js", bad], { timeout: 5000 });
    assert.equal(result.status, 1);
    assert.match(result.stderr.toString(), /Expected an HTTPS origin/);
  }
  await start();
  assert.equal(await page("TLSv1.2"), 200);
  assert.equal(await page("TLSv1.3"), 200);
  assert.equal(await page("TLSv1.3", "site.example"), 404);
  await assert.rejects(open("wrong", "https://site.example"), /502/);
  console.log("Kit gateway – IPv4 loopback, bare origin, TLS 1.2 and 1.3, Host and WebSocket origin checked");

  const [a, b, old, generic, hostname] = await desktop("start");
  const shop = { key: await deviceKeys() };
  const site = { key: await deviceKeys() };
  const firstShop = await login(0, shop, a);
  const firstSite = await login(1, site, b);
  await palette(0, firstShop);
  await palette(1, firstSite);
  await legacy(generic, "Herdr Native");
  await legacy(hostname, "cart-shop");
  console.log("Computer name – generic by default, system label only on explicit CLI request");
  const first = await legacy(old);
  first.ws.pause();
  const waiting = [first];
  while (waiting.length < 24) waiting.push(await legacy(old));
  assert.equal((await (await open(old)).closed)[0], 4009);
  // One old route at capacity, two independent paired machines still usable.
  await login(0, shop);
  await login(1, site);
  first.ws.resume();
  await stop();
  await desktop("lost");
  await start();
  await desktop("ready");
  await login(0, shop);
  await login(1, site);
  await legacy(old);
  console.log("OpenSSH – -W, stdio and legacy, 24 clients, busy refusal, paired and legacy reconnect");

  await stop();
  const token = await desktop("tunnel");
  await until(() => listens().includes(8741));
  assert.equal(await page(), 200);
  assert.equal((await (await open(old)).closed)[0], 4001);
  await legacy(token, "Herdr Native");
  const startTime = performance.now();
  await desktop("interrupt");
  await until(() => !listens().includes(8741));
  assert.equal(await page(), 502);
  await until(() => listens().includes(8741));
  const elapsed = Math.round(performance.now() - startTime);
  assert.ok(elapsed >= 4900 && elapsed < 10000, "expected the five-second reverse retry");
  await legacy(token, "Herdr Native");
  await desktop("close");
  await until(() => !listens().includes(8741));
  console.log("Reverse SSH – retry after " + elapsed + " ms, WSS restored and all SSH clients stopped");
}

try {
  await verify();
} finally {
  if (hub?.exitCode === null) hub.kill();
  control.end();
}
