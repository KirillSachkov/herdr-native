// Exercise Kit's installed loopback gateway as a peer of the native connector.
// Keep the original module and its dependencies in the companion checkout.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createRequire } from "node:module";
import { connect } from "node:net";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import test from "node:test";
import { pathToFileURL } from "node:url";

const here = pathToFileURL(process.env.HERDR_PHONE_MODULE);
const { WebSocket } = createRequire(here)("ws");
const { hub, channel, route } = await import(new URL("hub.js", here));
const key = "shop".repeat(8);
const address = route(key);
const origin = "https://shop.example";
const options = { timeout: 8000 };

async function gateway(t) {
  const { site, uplink } = hub(origin);
  const connections = [];
  t.after(async () => {
    // Let each endpoint clear its own real or simulated timers before
    // another test changes clocks.
    for (const { socket } of connections) socket.destroy();
    await Promise.all(connections.map(connection => connection.closed));
  });
  async function local(server) {
    server.on("connection", socket => {
      connections.push({ socket, closed: once(socket, "close") });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    t.after(() => server.close());
    return server.address().port;
  }
  const web = await local(site);
  const port = await local(uplink);
  const desktops = [];
  uplink.on("connection", socket => desktops.push(socket));
  async function computer(intro = { route: address }) {
    const socket = connect(port, "127.0.0.1");
    t.after(() => socket.destroy());
    await once(socket, "connect");
    const lines = createInterface({ input: socket })[Symbol.asyncIterator]();
    const next = async () => JSON.parse((await lines.next()).value);
    const send = packet => socket.write(JSON.stringify(packet) + "\n");
    const closed = once(socket, "close");
    send(intro);
    return { next, send, closed };
  }
  async function phone(first, autoPong = true) {
    const ws = new WebSocket("ws://127.0.0.1:" + web + "/socket", {
      origin, autoPong, headers: { Host: new URL(origin).host },
    });
    t.after(() => ws.terminate());
    await once(ws, "open");
    const closed = once(ws, "close").then(([code]) => code);
    if (first) ws.send(first);
    return { ws, closed };
  }
  return { computer, phone, desktops };
}

test("the gateway drops a silent computer after 65 seconds and frees its route", options, async t => {
  const { computer, phone, desktops } = await gateway(t);
  const first = await computer();
  first.send({ ping: true });
  assert.deepEqual(await first.next(), { pong: true });
  const session = await phone(key);
  assert.equal((await first.next()).open, true);
  assert.equal(desktops[0].timeout, 65000);
  desktops[0].emit("timeout");
  await first.closed;
  assert.equal(await session.closed, 4010);
  const second = await computer();
  second.send({ ping: true });
  assert.deepEqual(await second.next(), { pong: true });
  await phone(key);
  assert.equal((await second.next()).open, true);
});

test("a second desktop cannot take an occupied route or its phones", options, async t => {
  const { computer, phone } = await gateway(t);
  const old = await computer();
  old.send({ ping: true });
  assert.deepEqual(await old.next(), { pong: true });
  const a = await phone(key);
  const first = await old.next();
  assert.equal(first.open, true);
  await (await computer()).closed;

  // The registration namespaces are independent even for the same address.
  const paired = { v: 2, route: address, offer: null };
  const host = await computer(paired);
  assert.deepEqual(await host.next(), { registered: true, offer: null });
  await (await computer(paired)).closed;
  const modern = await phone("v2:" + address);
  const pending = await host.next();
  assert.equal(pending.route, address);
  assert.equal(pending.open, true);
  const b = await phone(key);
  const second = await old.next();
  assert.notEqual(first.session, second.session);
  for (const [desktop, ws, session] of [
    [old, a.ws, first.session], [old, b.ws, second.session], [host, modern.ws, pending.session],
  ]) {
    const data = once(ws, "message");
    desktop.send({ session, data: session });
    assert.equal((await data)[0].toString(), session);
  }
  assert.equal(await (await phone("incorrect")).closed, 4001);
});

test("idle sign-in expires at ten seconds and a connected phone must answer pings", options, async t => {
  t.mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  const { computer, phone } = await gateway(t);
  const desktop = await computer();
  desktop.send({ ping: true });
  assert.deepEqual(await desktop.next(), { pong: true });
  const silent = await phone();
  t.mock.timers.tick(9999);
  assert.equal(silent.ws.readyState, WebSocket.OPEN);
  t.mock.timers.tick(1);
  assert.equal(await silent.closed, 1006);

  const lost = await phone(key, false);
  const { session } = await desktop.next();
  const live = await phone(key);
  const other = await desktop.next();
  const ping = Promise.all([once(lost.ws, "ping"), once(live.ws, "ping")]);
  t.mock.timers.tick(25000);
  await ping;
  // Wait for the pong on the healthy socket before advancing another period.
  live.ws.send("before");
  assert.deepEqual(await desktop.next(), { session: other.session, data: "before" });
  t.mock.timers.tick(25000);
  assert.equal(await lost.closed, 1006);
  assert.deepEqual(await desktop.next(), { session, close: true });
  live.ws.send("after");
  assert.deepEqual(await desktop.next(), { session: other.session, data: "after" });
});

test("a backlogged phone disconnects independently at the gateway's four MB limit", options, async t => {
  const { computer, phone } = await gateway(t);
  const desktop = await computer();
  desktop.send({ ping: true });
  await desktop.next();
  const slow = await phone(key);
  const { session } = await desktop.next();
  const fast = await phone(key);
  const other = await desktop.next();
  // Inject the measured queue size instead of depending on kernel TCP buffers.
  let blocked, bytes = 4000000;
  t.mock.getter(WebSocket.prototype, "bufferedAmount", function () {
    blocked ??= this;
    return this === blocked ? bytes : 0;
  });
  const last = once(slow.ws, "message");
  desktop.send({ session, data: "last" });
  assert.equal((await last)[0].toString(), "last");
  ++bytes;
  desktop.send({ session, data: "full" });
  assert.equal(await slow.closed, 1006);
  assert.deepEqual(await desktop.next(), { session, close: true });
  const next = once(fast.ws, "message");
  desktop.send({ session: other.session, data: "next" });
  assert.equal((await next)[0].toString(), "next");
});

test("a stalled computer's pending writes are limited to sixteen MiB", () => {
  const input = new PassThrough();
  const output = new PassThrough();
  let stopped = 0;
  const send = channel(input, output, assert.fail, () => ++stopped);
  let bytes = 16 * 1024 * 1024;
  Object.defineProperty(output, "writableLength", { get: () => bytes });
  send({ ping: true });
  assert.deepEqual(JSON.parse(output.read().toString()), { ping: true });
  assert.equal(stopped, 0);
  ++bytes;
  send({ ping: true });
  bytes = 0;
  send({ ping: true });
  assert.equal(stopped, 1);
  assert.equal(output.read(), null);
  input.destroy();
  output.destroy();
});
