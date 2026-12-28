// Contract with KirillSachkov/herdr-kit@e59e4e188b2bcac3c3eb4a37dc373168ef8a0a42
// (mobile/steps.js and timeline.js, MIT). Run the supplied companion unchanged.
import assert from "node:assert/strict";
import { dirname, join } from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";

const root = dirname(process.env.HERDR_PHONE_MODULE);
const { timeline, unchanged } = await import(pathToFileURL(join(root, "timeline.js")));

test("a failed command updates only its step, even in a folded phone conversation", () => {
  const prompt = { id: "order", kind: "user", ts: 1 };
  const command = { id: "check", kind: "tool", tool: { icon: "terminal", st: "run" } };
  const failed = { ...command, tool: { ...command.tool, st: "error", out: "missing file" } };
  const reply = { id: "ready", kind: "text", text: "Delivery tomorrow", over: true, end: 2001 };
  const view = (step, folded) => timeline([prompt, step, reply], [], new Set(folded));
  const before = view(command);
  const after = view(failed);
  assert.equal(after.length, 4);
  assert.equal(after[1].seconds, 2);
  assert.equal(Object.hasOwn(after[1], "errors"), false);
  assert.ok(unchanged(before[1], after[1]));
  assert.ok(!unchanged(before[2], after[2]));
  assert.equal(after[2].item.tool.out, "missing file");
  assert.ok(unchanged(before[3], after[3]));
  const folded = [after[1].key];
  const closed = view(failed, folded);
  assert.ok(unchanged(view(command, folded)[1], closed[1]));
  assert.equal(Object.hasOwn(closed[1], "errors"), false);
  assert.deepEqual(closed.map(row => row.item), [prompt, undefined, reply]);
});
