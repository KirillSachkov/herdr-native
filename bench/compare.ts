// What an app costs with the same made-up life in it: bun bench/compare.ts <app> [--sessions 200] [--items 4000]
// Prints one line per figure and leaves them all in target/bench/<app>.json. Takes about a minute and a half; windows open on the screen.
// The machine must be quiet: the load of the others is printed beside the numbers.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { loadavg } from "node:os";
import { join } from "node:path";
import { family, middle, watch } from "./machine";

const [name = ""] = process.argv.slice(2), arg = (k: string, d: number) => { const i = process.argv.indexOf(`--${k}`); return i < 0 ? d : Number(process.argv[i + 1]); };
const apps: Record<string, () => Promise<any>> = { "herdr-kit": () => import("./herdr-kit") };
if (!apps[name]) { console.error(`Which app? ${Object.keys(apps).join(", ")}`); process.exit(2); }
const root = mkdtempSync("/var/tmp/hn-"), out: Record<string, any> = { app: name, at: new Date().toISOString(), load: loadavg().map(x => Math.round(x * 10) / 10) };
const say = (k: string, v: any) => { out[k] = v; console.log(k.padEnd(34), typeof v === "object" ? JSON.stringify(v) : v); };
let app: any;
try {
  say("load of the machine", out.load);
  app = await (await apps[name]()).start(root, arg("sessions", 200), arg("items", 4000));
  const look = (seconds: number) => watch(app.roots(), root, seconds, app.isAgent);
  await Bun.sleep(4000);
  say("at rest, no thread open", await look(8));
  const huge = await app.past(1);
  for (let k = 2; k <= 5; k++) await app.past(k);
  await Bun.sleep(3000);
  say("at rest, five past threads", await look(8));
  for (let k = 1; k <= 10; k++) await app.live(k, "hello");
  await Bun.sleep(5000);
  say("at rest, ten live threads", await look(8));
  const l: string[] = [];
  for (let k = 1; k <= 3; k++) l.push(await app.live(10 + k, "storm 14"));
  await Bun.sleep(2000);
  say("three agents talking", await look(8));
  await Bun.sleep(5000);
  const starts = [];
  for (let i = 0; i < 5; i++) { await app.close(); await Bun.sleep(700); starts.push(await app.open()); await Bun.sleep(700); }
  say("start, ms", Object.fromEntries(Object.keys(starts[0]).map(k => [k, Math.round(middle(starts.map((s: any) => s[k])))])));
  void huge;
} finally {
  await app?.end();
  await Bun.sleep(500);
  const left = family([], root);
  for (const p of left) { console.log("still running:", p.pid, p.command.slice(0, 120)); try { process.kill(p.pid); } catch {} }
  mkdirSync(join(import.meta.dir, "../target/bench"), { recursive: true });
  writeFileSync(join(import.meta.dir, `../target/bench/${name}.json`), JSON.stringify(out, null, 1));
  if (!process.argv.includes("--keep")) rmSync(root, { recursive: true, force: true }); else console.log(root);
}
process.exit(0);
