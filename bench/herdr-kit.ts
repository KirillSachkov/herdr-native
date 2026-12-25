// Herdr with herdr-kit in a home of its own: a scratch folder, stand-in agents, its own core session. Nothing of the person's is read or changed.
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { homedir } from "node:os";
import { connect } from "node:net";
import { until, windows } from "./machine";

const KIT = process.env.HERDR_KIT ?? "", HERDR = process.env.HERDR_BIN ?? join(import.meta.dir, "../target/release/herdr-app");
const uid = (n: number) => `${n.toString(16).padStart(8, "0")}-0000-4000-8000-000000000000`;

export async function start(root: string, sessions: number, items: number) {
  if (!existsSync(join(KIT, "target/release/herdr-kitd"))) throw new Error("HERDR_KIT names a clone of herdr-kit with its engine built: cargo build --release");
  const home = join(root, "home"), bin = join(root, "bin"), app = join(home, ".config/herdr-app"), state = join(root, "kit");
  for (const d of [bin, app, state, join(home, ".claude"), join(home, ".local/bin")]) mkdirSync(d, { recursive: true });
  for (const n of ["hc", "herdr-core"]) symlinkSync(join(homedir(), ".local/bin", n), join(bin, n));
  symlinkSync(process.execPath, join(bin, "bun"));
  for (const n of ["claude", "codex"]) { writeFileSync(join(bin, n), `#!/bin/sh\nexec "${process.execPath}" "${KIT}/tests/fake-${n}.ts" "$@"\n`); chmodSync(join(bin, n), 0o755); }
  // setup asks Herdr to check the mod, which it does through launchd at the lowest priority: up to a minute on a busy Mac, and no part of what is measured.
  writeFileSync(join(bin, "herdr-app"), `#!/bin/sh\n[ "$1" = check ] && exit 0\nexec "${HERDR}" "$@"\n`); chmodSync(join(bin, "herdr-app"), 0o755);
  writeFileSync(join(state, "lang"), "en");
  writeFileSync(join(app, "settings.json"), JSON.stringify({ zoom: 1, appearance: "light" }));
  writeFileSync(join(app, "shared.json"), JSON.stringify({ "frame.welcomed": true, layout: "main" }));
  execFileSync(process.execPath, [join(KIT, "tests/seed.ts"), home, String(sessions), String(items)]);
  const env: Record<string, string> = {
    HOME: home, USER: process.env.USER!, TMPDIR: process.env.TMPDIR!, SHELL: "/bin/zsh", LANG: "en_US.UTF-8", PATH: `${bin}:${join(home, ".local/bin")}:/usr/bin:/bin:/usr/sbin:/sbin`,
    HERDR_APP_HOME: app, HERDR_KIT_STATE: state, XDG_STATE_HOME: join(root, "state"), XDG_CONFIG_HOME: join(home, ".config"), HC_SESSION: `hn${root.slice(-5)}`,
    HERDR_APP_BENCH: join(root, "frames.jsonl"), HERDR_APP_NO_SOUND: "1", HERDR_APP_BACKGROUND: "1", HERDR_APP_NO_UPDATE: "1", HERDR_TELEMETRY: "0", DO_NOT_TRACK: "1",
  };
  const run = (p: string, ...a: string[]) => execFileSync(p, a, { env, cwd: home, stdio: ["ignore", "pipe", "pipe"], timeout: 20_000 }).toString();
  run("/bin/sh", "-c", "hc server start");
  let child: ReturnType<typeof spawn>;
  const core = (): number[] => { const s = JSON.parse(run(join(bin, "hc"), "server", "status", "--json") || "{}"); return [s.pid, ...(s.holders ?? []).map((h: any) => h.pid)].filter(Boolean); };
  /** Opens the window; milliseconds until it is on the screen and until it answers with its layout. */
  const open = async () => {
    const t = performance.now();
    child = spawn(HERDR, [], { env, cwd: home, stdio: ["ignore", "ignore", "ignore"] });
    const shown = await until("the window", () => windows().some(w => w[0] === child.pid) && performance.now() - t);
    const answers = await until("the window's answer", () => { try { return JSON.parse(run(HERDR, "status")).layout && performance.now() - t; } catch { return 0; } });
    return { shown, answers };
  };
  const close = async () => { child.kill("SIGTERM"); await until("the window's end", () => child.exitCode !== null || child.signalCode !== null); };
  await open();
  await until("Herdr's own files", () => existsSync(join(app, "layouts/main.json")));
  run(join(KIT, "target/release/herdr-kitd"), "setup", join(KIT, "herdr/mods/kit"));
  run(HERDR, "do", "layout.switch", "--name", "kit");
  const at = await until("the engine", () => JSON.parse(readFileSync(join(state, "daemon.json"), "utf8")));
  const ws = new WebSocket(`ws://127.0.0.1:${at.port}`), wait = new Map<number, (v: any) => void>();
  let n = 0;
  await new Promise(r => { ws.onopen = r; });
  ws.send(JSON.stringify({ token: at.token }));
  ws.onmessage = m => { ws.send('{"ack":1}'); for (const v of JSON.parse(m.data as string)) wait.get(v.id)?.(v); };
  const call = async (op: string, o = {}) => { const id = ++n, v = await new Promise<any>(r => { wait.set(id, r); ws.send(JSON.stringify({ id, op, ...o })); }); if (!v.ok) throw new Error(`${op}: ${v.error}`); return v.data; };
  mkdirSync(join(home, "work/shop/src"), { recursive: true });
  /** Input played by the window itself (src/drive.rs) and what the frames cost meanwhile. */
  const drive = (...steps: object[]) => new Promise<any>((ok, no) => {
    const s = connect(join(app, "herdr-app.sock")); let text = "";
    s.on("connect", () => s.write(`${JSON.stringify({ drive: steps })}\n`)); s.on("data", d => { text += d; }); s.on("error", no);
    s.on("close", () => { const v = JSON.parse(text || "{}"); v.frames === undefined ? no(new Error(v.error ?? "HERDR_BIN is built without --features bench")) : ok(v); });
  });
  return {
    name: "Herdr with herdr-kit", open, close, call, drive, run: (...a: string[]) => run(HERDR, ...a),
    roots: () => [child.pid!, ...core()],
    isAgent: (p: { command: string }) => p.command.includes("/fake-"),
    /** Opens a past conversation as a thread; the first is the long one. */
    past: async (k: number) => (await call("chat.new", { agent: "claude", session: uid(k), cwd: `${home}/work/project-${k - 1}`, title: k === 1 ? "Huge talk" : `Task ${k - 1}` })).chat as string,
    /** A new thread whose agent has been started and has answered. */
    live: async (k: number, text: string) => { const c = (await call("chat.new", { agent: "claude", cwd: `${home}/work/shop`, title: `Live ${k}`, mode: "full" })).chat as string; await call("chat.send", { chat: c, text, files: [] }); return c; },
    end: async () => {
      ws.close();
      await close().catch(() => child.kill("SIGKILL"));
      try { run(join(home, ".local/bin/herdr-kitd"), "stop"); } catch {}
      try { for (const t of JSON.parse(run(join(bin, "hc"), "ls", "--json")).terminals ?? []) run(join(bin, "hc"), "kill", t.address); } catch {}
      try { run(join(bin, "hc"), "server", "stop"); } catch {}
    },
  };
}
