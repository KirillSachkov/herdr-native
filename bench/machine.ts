// What a program and everything it started cost this Mac: memory as Activity Monitor counts it, processor time, wakeups.
// Memory is `phys_footprint`, not RSS: RSS counts the pages Chromium's processes share once for each of them.
import { dlopen, FFIType, ptr } from "bun:ffi";
import { execFileSync } from "node:child_process";
import { mkdirSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";

const proc = dlopen("/usr/lib/libproc.dylib", { proc_pid_rusage: { args: [FFIType.i32, FFIType.i32, FFIType.ptr], returns: FFIType.i32 } });
const sys = dlopen("/usr/lib/libSystem.dylib", { mach_timebase_info: { args: [FFIType.ptr], returns: FFIType.i32 } });
const base = new Uint32Array(2);
sys.symbols.mach_timebase_info(ptr(base));

export type Process = { pid: number; parent: number; command: string };
export type Cost = { footprint: number; rss: number; cpu: number; wakeups: number; instructions: number };

/** One process so far, null when it is gone. `cpu` is in seconds, sizes are in bytes. */
export function cost(pid: number): Cost | null {
  const b = new BigUint64Array(64); // rusage_info_v4: a uuid of 16 bytes, then 64-bit fields
  if (proc.symbols.proc_pid_rusage(pid, 4, ptr(b)) !== 0) return null;
  const f = (i: number) => Number(b[2 + i]), seconds = (ticks: number) => (ticks * base[0]) / base[1] / 1e9;
  return { cpu: seconds(f(0) + f(1)), wakeups: f(2) + f(3), rss: f(6), footprint: f(7), instructions: f(29) };
}

export function processes(): Process[] {
  const text = execFileSync("ps", ["-axo", "pid=,ppid=,command="], { maxBuffer: 64 << 20 }).toString();
  return text.split("\n").flatMap(l => { const m = /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(l); return m ? [{ pid: +m[1], parent: +m[2], command: m[3] }] : []; });
}

/** `roots`, all that came from them, and whatever names `mark` (a scratch folder) in its command: a daemon leaves its parent. */
export function family(roots: number[], mark?: string): Process[] {
  const all = processes(), ours = new Set(roots);
  if (mark) for (const p of all) if (p.command.includes(mark) && p.pid !== process.pid) ours.add(p.pid);
  for (let grew = true; grew; ) {
    grew = false;
    for (const p of all) if (!ours.has(p.pid) && ours.has(p.parent)) { ours.add(p.pid); grew = true; }
  }
  return all.filter(p => ours.has(p.pid) && p.pid !== process.pid);
}

export type Sample = { app: Sum; agents: Sum };
/** `work`: millions of instructions a second. Unlike the share of a core it does not depend on how fast the core runs just now. */
export type Sum = { processes: number; mb: number; cpu: number; wakeups: number; work: number };

/** Memory at the end and the processor's share over `seconds`. Agents are counted apart: they cost the same in every app. */
export async function watch(roots: number[], mark: string, seconds: number, isAgent: (p: Process) => boolean): Promise<Sample> {
  const before = new Map(family(roots, mark).map(p => [p.pid, cost(p.pid)])), t = performance.now();
  await Bun.sleep(seconds * 1000);
  const took = (performance.now() - t) / 1000, sum = (): Sum => ({ processes: 0, mb: 0, cpu: 0, wakeups: 0, work: 0 }), r = { app: sum(), agents: sum() };
  for (const p of family(roots, mark)) {
    const now = cost(p.pid), was = before.get(p.pid);
    if (!now) continue;
    const s = isAgent(p) ? r.agents : r.app;
    s.processes++;
    s.mb += now.footprint / 2 ** 20;
    s.cpu += ((now.cpu - (was?.cpu ?? 0)) / took) * 100;
    s.work += (now.instructions - (was?.instructions ?? 0)) / took / 1e6;
    s.wakeups += (now.wakeups - (was?.wakeups ?? 0)) / took;
  }
  for (const s of [r.app, r.agents]) { s.mb = Math.round(s.mb); s.cpu = Math.round(s.cpu * 10) / 10; s.wakeups = Math.round(s.wakeups); s.work = Math.round(s.work); }
  return r;
}

/** Windows on the screen, from the system's own list: `[pid, width, height]`. Needs no permission. */
export function windows(): [number, number, number][] {
  const here = dirname(Bun.fileURLToPath(import.meta.url)), tool = join(here, "../target/bench/windows");
  if (!existsSync(tool)) {
    mkdirSync(dirname(tool), { recursive: true });
    execFileSync("swiftc", ["-O", "-o", tool, join(here, "windows.swift")]);
  }
  return execFileSync(tool).toString().split("\n").filter(Boolean).map(l => l.split(" ").map(Number) as [number, number, number]);
}

export const middle = (l: number[]) => [...l].sort((a, b) => a - b)[l.length >> 1];
export async function until<T>(what: string, f: () => T | Promise<T>, ms = 20_000, every = 20): Promise<NonNullable<T>> {
  const end = performance.now() + ms;
  for (;;) {
    const v = await Promise.resolve().then(f).catch(() => undefined);
    if (v) return v as NonNullable<T>;
    if (performance.now() > end) throw new Error(`${what}: not in ${ms / 1000} s`);
    await Bun.sleep(every);
  }
}
