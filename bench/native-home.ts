// Two benches may share the same executable. Each owns only its own child
// and shuts it down through its own authenticated engine socket.
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync } from "node:fs";
import { basename, join } from "node:path";

function running(child: ChildProcess) {
  return child.pid !== undefined && child.exitCode === null && child.signalCode === null;
}

export class NativeHome {
  readonly root = realpathSync(mkdtempSync("/tmp/hnb-"));
  readonly env = {
    PATH: "/usr/bin:/bin", HOME: join(this.root, "home"), LANG: "en_US.UTF-8",
    HERDR_APP_HOME: join(this.root, "profile"), HERDR_NATIVE_HOME: join(this.root, "state"),
    HC_SESSION: "test-" + basename(this.root), STAND_IN_HOME: join(this.root, "agent"),
    HERDR_NATIVE_PREVIEW: "",
  };
  private server?: ChildProcess;
  private get engine() { return join(this.built, "herdr-native-engine"); }

  constructor(private readonly built: string) {
    this.env.HERDR_NATIVE_PREVIEW = join(built, "examples/stand-in");
  }

  get pid() {
    if (!this.server || !running(this.server)) throw new Error("the benchmark engine has exited");
    return this.server.pid!;
  }

  async start() {
    if (this.server) throw new Error("a running benchmark already owns this home");
    const { env } = this;
    for (const dir of ["home/.local/bin", "agent", "work/shop", "state", "profile"]) {
      mkdirSync(join(this.root, dir), { recursive: true, mode: 0o700 });
    }
    const agent = realpathSync(env.HERDR_NATIVE_PREVIEW);
    env.HERDR_NATIVE_PREVIEW = agent;
    for (const name of ["claude", "codex"]) symlinkSync(agent, join(env.HOME, ".local/bin", name));
    const server = this.server = spawn(this.engine, ["engine"], { env, cwd: this.root, stdio: ["ignore", "ignore", "inherit"] });
    let failed: Error | undefined;
    server.on("error", err => { failed = err; });
    const deadline = performance.now() + 20_000;
    while (!existsSync(join(env.HERDR_NATIVE_HOME, "run/engine"))) {
      await Bun.sleep(20);
      if (failed) throw failed;
      if (!running(server) || performance.now() > deadline) throw new Error("the benchmark engine did not start");
    }
  }

  async end(keep = false) {
    try {
      const server = this.server;
      if (server?.pid === undefined) return;
      const result = spawnSync(this.engine, ["stop"], {
        env: this.env, cwd: this.root, encoding: "utf8", timeout: 20_000,
      });
      const deadline = performance.now() + 3000;
      while (running(server) && performance.now() < deadline) await Bun.sleep(20);
      if (running(server)) {
        server.kill("SIGKILL");
        throw new Error("the benchmark engine did not exit after stop");
      }
      if (result.status !== 0) throw result.error ?? new Error(result.stderr);
    } finally {
      if (keep) console.log(this.root);
      else rmSync(this.root, { recursive: true, force: true });
    }
  }
}
