// bun test bench/native-home.test.ts after cargo build -p engine --bins.
import { expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { NativeHome } from "./native-home";

test("stopping one of two benches using the same engine leaves its neighbour alive", async () => {
  const built = mkdtempSync("/tmp/hnb-bin-");
  const a = new NativeHome(built), b = new NativeHome(built);
  try {
    const engine = join(import.meta.dir, "../target/debug/herdr-native-engine");
    symlinkSync(realpathSync(engine), join(built, "herdr-native-engine"));
    mkdirSync(join(built, "examples"));
    writeFileSync(join(built, "examples/stand-in"), "#!/bin/sh\nexit 42\n", { mode: 0o700 });
    expect(a.env.HERDR_APP_HOME).not.toBe(b.env.HERDR_APP_HOME);
    expect(a.env.HERDR_NATIVE_HOME).not.toBe(b.env.HERDR_NATIVE_HOME);
    expect(a.env.HC_SESSION).not.toBe(b.env.HC_SESSION);
    await a.start();
    await b.start();
    const other = b.pid;
    expect(a.pid).not.toBe(other);
    await a.end();
    expect(existsSync(a.root)).toBeFalse();
    expect(b.pid).toBe(other);
    expect(existsSync(join(b.env.HERDR_NATIVE_HOME, "run/engine"))).toBeTrue();
    await b.end();
    expect(existsSync(b.root)).toBeFalse();
  } finally {
    try {
      await Promise.all([a, b].filter(h => existsSync(h.root)).map(h => h.end()));
    } finally {
      rmSync(built, { recursive: true, force: true });
    }
  }
}, 30_000);

test("a missing stand-in fails before opening an engine and leaves no home behind", async () => {
  const built = mkdtempSync("/tmp/hnb-bin-");
  const home = new NativeHome(built);
  try {
    await expect(home.start()).rejects.toThrow();
  } finally {
    await home.end();
    rmSync(built, { recursive: true, force: true });
  }
  expect(existsSync(home.root)).toBeFalse();
});
