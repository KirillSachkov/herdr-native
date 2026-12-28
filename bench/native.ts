// What the native window costs with a made-up life in it: bun bench/native.ts [--check] [--front]
// First: cargo build --release -p engine -p desk --bins --examples
// Memory, processor and start are held to the budgets of docs/native/architecture.md. About a minute.
// The window opens behind the others, and macOS draws nothing of a window that is covered: `--front` puts it before them and takes the keyboard.
import { spawn, type ChildProcess } from "node:child_process";
import { accessSync, constants, existsSync, readFileSync, writeFileSync } from "node:fs";
import { connect } from "node:net";
import { loadavg } from "node:os";
import { join } from "node:path";
import { cost, family, middle, until, watch, windows } from "./machine";
import { NativeHome } from "./native-home";

const built = join(import.meta.dir, "../target/release"), home = new NativeHome(built), { root } = home;
const over: string[] = [];
const say = (what: string, value: number, unit: string, budget?: number) => {
  console.log(what.padEnd(46), `${value} ${unit}`, budget === undefined ? "" : `of ${budget}`);
  if (budget !== undefined && value > budget) over.push(what);
};

let app: ChildProcess, drawn = 0;
/** Milliseconds until the system shows the window. */
async function open() {
  if (ending) throw new Error("benchmark stopped");
  const env = { ...home.env, ...(process.argv.includes("--front") ? {} : { HERDR_NATIVE_BACKGROUND: "1" }), HERDR_NATIVE_DRAWN: "1" };
  const began = performance.now();
  app = spawn(join(built, "herdr-native"), { env, cwd: root, stdio: ["ignore", "ignore", "pipe"] });
  let failed: Error | undefined;
  app.on("error", err => { failed = err; });
  app.stderr!.on("data", d => { for (const l of String(d).split("\n")) if (l.startsWith("drawn ")) drawn = Number(l.slice(6)); else if (l) console.error(l); });
  await until("the window", () => failed || windows().some(w => w[0] === app.pid), 20_000, 5);
  if (failed) throw failed;
  return performance.now() - began;
}
const close = async () => { app.kill("SIGTERM"); await until("the end of the window", () => app.exitCode !== null || app.signalCode !== null); };

// The engine as any other program talks to it.
const waits = new Map<number, (v: any) => void>(), rows = new Map<string, any>();
let socket: ReturnType<typeof connect>, calls = 0;
function ask(request: object) {
  const id = ++calls;
  return new Promise<void>((resolve, reject) => {
    if (socket.destroyed) return reject(new Error("the engine disconnected"));
    const timer = setTimeout(() => {
      waits.delete(id);
      reject(new Error("missing engine receipt " + id));
    }, 20_000);
    waits.set(id, error => {
      clearTimeout(timer);
      if (error) reject(new Error(JSON.stringify(error)));
      else resolve();
    });
    socket.write(`${JSON.stringify({ id, ...request })}\n`);
  });
}
async function meet() {
  const at = join(root, "state/run/engine");
  await until("the engine", () => existsSync(at));
  socket = connect(at);
  const disconnected = () => {
    for (const reply of waits.values()) reply("the engine disconnected");
    waits.clear();
  };
  socket.on("error", disconnected);
  socket.on("close", disconnected);
  socket.write(readFileSync(at + ".key"));
  let text = "";
  socket.on("data", d => {
    text += d;
    for (let n; (n = text.indexOf("\n")) >= 0; text = text.slice(n + 1)) {
      const news = JSON.parse(text.slice(0, n));
      if (news.is === "reply") { waits.get(news.to)?.(news.error); waits.delete(news.to); }
      for (const r of news.is === "rows" ? news.rows : []) rows.set(r.chat, r);
    }
  });
  await ask({ do: "hello", version: Number(/VERSION: u32 = (\d+)/.exec(readFileSync(join(import.meta.dir, "../crates/talk/src/wire.rs"), "utf8"))![1]) });
}
let made = 0;
const begin = async () => { const chat = crypto.randomUUID(); await ask({ do: "new", chat, agent: made++ % 2 ? "codex" : "claude", folder: join(root, "work/shop") }); return chat; };
const tell = (chat: string, text: string) => ask({ do: "send", chat, message: { id: crypto.randomUUID(), text } });
const idle = (chat: string, turns: number) => until(`turn ${turns}`, () => rows.get(chat)?.status === "idle" && rows.get(chat).turn >= turns, 60_000);
const roots = () => [app.pid!, home.pid];
const isAgent = (p: { command: string }) => p.command.includes("/home/.local/bin/");
/** The processor of each kind of process of ours, to see where it goes. */
async function apart(seconds: number) {
  const all = family(roots()).filter(p => !isAgent(p)), was = new Map(all.map(p => [p.pid, cost(p.pid)?.cpu ?? 0])), sum: Record<string, number> = {};
  await Bun.sleep(seconds * 1000);
  for (const p of all) { const kind = p.command.includes(" host ") ? "hosts" : p.command.includes("-engine") ? "engine" : "window"; sum[kind] = (sum[kind] ?? 0) + ((cost(p.pid)?.cpu ?? 0) - was.get(p.pid)!) / seconds * 100; }
  return Object.entries(sum).map(([k, v]) => `${k} ${v.toFixed(1)} %`).join(", ");
}
const look = (seconds: number) => watch(roots(), "", seconds, isAgent);

let ending: Promise<void> | undefined;
async function cleanup() {
  socket?.destroy();
  if (app) await close().catch(() => app.kill("SIGKILL"));
  await home.end(process.argv.includes("--keep"));
}
const finish = () => ending ??= cleanup();
for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.once(signal, () => { void finish().finally(() => process.exit(1)); });
}

try {
  console.log("load of the machine", loadavg().map(x => x.toFixed(1)).join(" "));
  accessSync(join(built, "herdr-native"), constants.X_OK);
  await home.start();
  await open();
  await meet();
  const chats: string[] = [];
  for (let n = 0; n < 5; n++) { chats.push(await begin()); await tell(chats[n], "count 400 every 0 steps"); }
  for (const c of chats) await idle(c, 1);
  // A long one: a thousand turns more, three items each.
  for (let n = 0; n < 1000; n++) await tell(chats[4], "count 120 every 0");
  await idle(chats[4], 1001);
  await close();
  await Bun.sleep(300);
  // It opens on a thread, as after a day of work, and is asked to walk through all five.
  const file = join(root, "state/window.json"), kept = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
  const starts = [];
  for (const chat of [...chats, chats[4]]) { writeFileSync(file, JSON.stringify({ ...kept, open: chat })); starts.push(await open()); await Bun.sleep(500); if (starts.length < 6) await close(); }
  say("start, the middle of six", Math.round(middle(starts)), "ms", 400);
  await Bun.sleep(4000);
  const rest = await look(10);
  say("window and engine, a long thread open", rest.app.mb, "MB", 205);
  say("work at rest", rest.app.work, "million instructions a second", 20);
  say("processor at rest", rest.app.cpu, "%");
  say("wakeups at rest", rest.app.wakeups, "a second");
  for (const c of [chats[4], chats[1], chats[2]]) await tell(c, "count 4000 every 8 in paragraphs");
  await Bun.sleep(1500);
  const before = drawn, busy = await look(10);
  const frames = (drawn - before) / 10;
  if (frames < 5) console.log(`the window is covered or the screen sleeps, ${frames} frames a second: the processor below is without drawing`);
  else say("frames drawn", Math.round(frames), "a second");
  say("the same with three agents talking", busy.app.mb, "MB", 215);
  say("work with three agents talking", busy.app.work, "million instructions a second", 600);
  say("processor with three agents talking", busy.app.cpu, "%");
  console.log("  of it", await apart(5));
} finally {
  await finish();
}
if (process.argv.includes("--check") && over.length) { console.error("over budget:", over.join(", ")); process.exit(1); }
process.exit(0);
