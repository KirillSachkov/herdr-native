// Starts a copy of an installed Electron app with a home of its own and drives it over the DevTools protocol.
// The copy is an APFS clone: it takes no room, and an app that updates itself touches the copy, not what the person has installed.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";
import { until } from "./machine";

export class Page {
  #n = 0; #wait = new Map<number, { ok: (v: any) => void; no: (e: Error) => void }>();
  private constructor(private ws: WebSocket) {}
  static async connect(url: string) {
    const ws = new WebSocket(url), p = new Page(ws);
    await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
    ws.onmessage = m => { const v = JSON.parse(m.data as string), w = p.#wait.get(v.id); if (!w) return; p.#wait.delete(v.id); v.error ? w.no(new Error(v.error.message)) : w.ok(v.result); };
    ws.onclose = () => { for (const w of p.#wait.values()) w.no(new Error("the page is gone")); };
    return p;
  }
  send(method: string, params = {}): Promise<any> { const id = ++this.#n; return new Promise((ok, no) => { this.#wait.set(id, { ok, no }); this.ws.send(JSON.stringify({ id, method, params })); }); }
  async run<T = any>(expression: string): Promise<T> {
    const r = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  }
  async click(x: number, y: number) { for (const type of ["mousePressed", "mouseReleased"]) await this.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }); }
  /** Clicks the middle of the first element `find` (an expression) gives. */
  async press(find: string) { const at = await until(find, () => this.run(`(() => { const e = ${find}; if (!e) return null; const b = e.getBoundingClientRect(); return b.width ? [b.x + b.width / 2, b.y + b.height / 2] : null; })()`), 10_000, 60) as [number, number]; await this.click(...at); }
  async type(text: string) { await this.send("Input.insertText", { text }); }
  async key(key: string, code = key, modifiers = 0, windowsVirtualKeyCode = key === "Enter" ? 13 : key === "Escape" ? 27 : key.toUpperCase().charCodeAt(0)) { for (const type of ["rawKeyDown", "keyUp"]) await this.send("Input.dispatchKeyEvent", { type, key, code, modifiers, windowsVirtualKeyCode, ...(key === "Enter" && type === "rawKeyDown" ? { text: "\r" } : {}) }); }
  async shot(file: string) { const r = await this.send("Page.captureScreenshot", { format: "png" }); await Bun.write(file, Buffer.from(r.data, "base64")); }
  close() { this.ws.close(); }
}

export async function launch(root: string, installed: string, env: Record<string, string>, more: string[] = []) {
  const copy = join(root, basename(installed)), data = join(root, "data");
  if (!existsSync(copy)) execFileSync("cp", ["-Rc", installed, copy]);
  mkdirSync(data, { recursive: true });
  const name = execFileSync("plutil", ["-extract", "CFBundleExecutable", "raw", join(copy, "Contents/Info.plist")]).toString().trim(), t = performance.now();
  const child = spawn(join(copy, "Contents/MacOS", name), [`--user-data-dir=${data}`, "--remote-debugging-port=0", "--use-mock-keychain", "--password-store=basic", ...more, "-ApplePersistenceIgnoreState", "YES"], { env, cwd: env.HOME, stdio: ["ignore", Bun.file(join(root, "app.log")) as any && "ignore", "ignore"] });
  const port = await until("the DevTools port", () => existsSync(join(data, "DevToolsActivePort")) && readFileSync(join(data, "DevToolsActivePort"), "utf8").split("\n")[0], 30_000);
  const targets = async () => (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()) as { type: string; url: string; title: string; webSocketDebuggerUrl: string }[];
  return { child, started: t, port, targets };
}
