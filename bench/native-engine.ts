import { existsSync, readFileSync } from "node:fs";
import { connect } from "node:net";
import { join } from "node:path";
import { until } from "./machine";

// One authenticated client per synthetic home. Keep its receipts and rows apart.
export function engineConnection(root: string) {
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
  async function meet(version = Number(/VERSION: u32 = (\d+)/.exec(readFileSync(join(import.meta.dir, "../crates/talk/src/wire.rs"), "utf8"))![1])) {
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
    await ask({ do: "hello", version });
  }
  return { meet, ask, rows, close: () => socket?.destroy() };
}
