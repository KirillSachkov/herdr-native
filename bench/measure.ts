// What this app costs with a made-up life in it: HERDR_KIT=<clone> bun bench/measure.ts [--sessions 200] [--items 4000]
// Wants a build with `--features bench`. Prints one line per figure and leaves them all in target/bench/figures.json. Takes about a minute and a half; a window opens on the screen.
// The machine must be quiet: the load of the others is printed beside the numbers.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { loadavg } from "node:os";
import { join } from "node:path";
import { start } from "./herdr-kit";
import { family, middle, watch } from "./machine";

const arg = (k: string, d: number) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : Number(process.argv[i + 1]); };
const root = mkdtempSync("/var/tmp/hn-"), out: Record<string, any> = { at: new Date().toISOString(), load: loadavg().map(x => Math.round(x * 10) / 10) };
const say = (k: string, v: any) => { out[k] = v; console.log(k.padEnd(34), typeof v === "object" ? JSON.stringify(v) : v); };
let app: any;
try {
  say("load of the machine", out.load);
  app = await start(root, arg("sessions", 200), arg("items", 4000));
  // macOS stops drawing a window that others cover, and then it costs half of what it should.
  const seen = async () => { if (!(await app.drive({ wait: 200 }, { key: "cmd-shift-/" }, { wait: 400 }, { key: "escape" }, { wait: 300 })).frames) throw new Error("the window is covered or the screen sleeps: these figures would be false"); };
  const look = (seconds: number) => watch(app.roots(), root, seconds, app.isAgent);
  await seen();
  await Bun.sleep(4000);
  say("at rest, no thread open", await look(8));
  await app.past(1);
  for (let k = 2; k <= 5; k++) await app.past(k);
  await Bun.sleep(3000);
  say("at rest, five past threads", await look(8));
  // Threads are numbered from the newest, so the long one is the fifth.
  const switches = [];
  for (let i = 0; i < 15; i++) switches.push({ key: `cmd-${(i % 5) + 1}` }, { wait: 250 });
  say("switching threads, 4 a second", await app.drive(...switches));
  await app.drive({ key: "cmd-5" }, { wait: 1500 });
  say("scrolling the long thread up", await app.drive({ wheel: 40, x: 700, y: 400, times: 360, every: 8 }, { wait: 300 }));
  say("and down", await app.drive({ wheel: -40, x: 700, y: 400, times: 360, every: 8 }, { wait: 300 }));
  await app.live(0, "storm 9"); await Bun.sleep(1500);
  await app.drive({ key: "cmd-1" }, { wait: 800 });
  say("an answer that streams on screen", await app.drive({ wait: 5000 }));
  for (let k = 1; k <= 9; k++) await app.live(k, "hello");
  await Bun.sleep(5000);
  say("at rest, ten live threads", await look(8));
  const l: string[] = [];
  for (let k = 1; k <= 3; k++) l.push(await app.live(10 + k, "storm 14"));
  await Bun.sleep(2000);
  say("three agents talking", await look(8));
  await seen();
  await Bun.sleep(5000);
  const starts = [];
  for (let i = 0; i < 5; i++) { await app.close(); await Bun.sleep(700); starts.push(await app.open()); await Bun.sleep(700); }
  say("start, ms", Object.fromEntries(Object.keys(starts[0]).map(k => [k, Math.round(middle(starts.map((s: any) => s[k])))])));
} finally {
  await app?.end();
  await Bun.sleep(500);
  const left = family([], root);
  for (const p of left) { console.log("still running:", p.pid, p.command.slice(0, 120)); try { process.kill(p.pid); } catch {} }
  mkdirSync(join(import.meta.dir, "../target/bench"), { recursive: true });
  writeFileSync(join(import.meta.dir, `../target/bench/figures.json`), JSON.stringify(out, null, 1));
  if (!process.argv.includes("--keep")) rmSync(root, { recursive: true, force: true }); else console.log(root);
}
process.exit(0);
