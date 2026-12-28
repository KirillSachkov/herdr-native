// macOS only. cargo build --locked -p engine --bins && bun bench/codex.ts
// The installed Codex CLI prepares four empty threads. No prompts or sign-in.
// Both arms use a new private home and deny inbound and outbound IP traffic.
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { cost, family, until } from "./machine";
import { engineConnection } from "./native-engine";

const real = Bun.which("codex");
if (!real) throw new Error("Install Codex with app-server Unix socket support first");
const built = process.argv.includes("--release") ? "release" : "debug";
const engine = join(import.meta.dir, "../target", built, "herdr-native-engine");
const sandbox = "/usr/bin/sandbox-exec";
const args = ["-p", '(version 1) (allow default) (deny network-outbound (remote ip "*:*")) (deny network-inbound (local ip "*:*"))'];
const chats = ["shop", "site", "tools", "web"];

async function measure(codex: string, shared: boolean) {
  const root = mkdtempSync("/tmp/hn-codex-");
  const env = {
    PATH: "/usr/bin:/bin:/usr/sbin:/sbin", HOME: join(root, "home"), TMPDIR: join(root, "tmp"),
    CODEX_HOME: join(root, "codex"), OPENAI_BASE_URL: "http://127.0.0.1:9",
    HERDR_APP_HOME: join(root, "app"), HERDR_NATIVE_HOME: join(root, "state"), HC_SESSION: basename(root),
    HERDR_NATIVE_LIMITS: "6000,600000,600000", HERDR_NATIVE_SHARED_CODEX: shared ? "1" : "0",
  };
  const opts = { env, cwd: root, timeout: 20_000 };
  const client = engineConnection(root);
  let child: ChildProcess | undefined;
  let ending: Promise<void> | undefined;
  async function end() {
    client.close();
    if (child?.pid && child.exitCode === null && child.signalCode === null) {
      execFileSync(sandbox, [...args, engine, "stop"], opts);
      await until("engine exit", () => child!.exitCode !== null || child!.signalCode !== null);
      if (child.exitCode !== 0) throw new Error("abnormal engine exit");
    }
    rmSync(root, { recursive: true, force: true });
  }
  const finish = () => ending ??= end();
  const cancel = () => { void finish().finally(() => process.exit(1)); };
  try {
    for (const dir of ["home/.local/bin", "codex", "app", "state", "tmp", ...chats]) {
      mkdirSync(join(root, dir), { mode: 0o700, recursive: true });
    }
    writeFileSync(join(env.CODEX_HOME, "config.toml"), 'cli_auth_credentials_store = "file"\n');
    symlinkSync(codex, join(env.HOME, ".local/bin/codex"));
    const version = execFileSync(sandbox, [...args, engine, "--version"], opts).toString();
    const wire = Number(/wire (\d+)/.exec(version)?.[1]);
    if (!wire) throw new Error("unknown engine version");
    console.log(built, version.trim(), execFileSync(sandbox, [...args, codex, "--version"], opts).toString().trim());
    process.once("SIGTERM", cancel);
    process.once("SIGINT", cancel);
    child = spawn(sandbox, [...args, engine, "engine"], { cwd: root, env, stdio: ["ignore", "ignore", "inherit"] });
    await client.meet(wire);
    for (const chat of chats) {
      const plan = { chat, agent: "codex", folder: join(root, chat) };
      await client.ask({ do: "ahead", ...plan });
      await Bun.sleep(1500);
      await client.ask({ do: "new", ...plan });
      await client.ask({ do: "watch", chat });
      await client.ask({ do: "unwatch", chat });
      await until("Codex session", () => client.rows.get(chat)?.session);
    }
    await Bun.sleep(2000);
    const sessions = chats.map(c => client.rows.get(c));
    if (sessions.some(r => !r?.session || r.status !== "idle") || new Set(sessions.map(r => r.session)).size !== chats.length) {
      throw new Error("expected separate idle sessions");
    }
    const group = family([child.pid!]);
    const servers = group.filter(p => p.command.includes(" app-server")).length;
    if (servers !== (shared ? 1 : chats.length) || !existsSync(join(root, "state/run/engine"))) {
      throw new Error("unexpected Codex process count");
    }
    const sum = group.reduce((n, p) => n + (cost(p.pid)?.footprint ?? NaN), 0);
    if (!Number.isFinite(sum) || sum <= 0) throw new Error("incomplete memory sample");
    console.log({ shared, servers, processes: group.length, footprintMB: sum / 1e6 });
  } finally {
    await finish();
    process.off("SIGTERM", cancel);
    process.off("SIGINT", cancel);
  }
}
for (const shared of process.argv.includes("--reverse") ? [true, false] : [false, true]) await measure(real, shared);
