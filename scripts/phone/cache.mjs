// Run the actual served worker, including its list of shell assets. A visitor can
// skip releases and keep a cache older than the one the installer removes.
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";

export async function checkCache(visit, origin) {
  const versions = new Map();
  let offline = false;
  const path = request => new URL(request.url, origin).pathname;
  const request = name => ({ url: new URL(name, origin).href, method: "GET" });
  async function fetch(req) {
    assert.equal(new URL(req.url).origin, origin);
    if (offline) throw new Error("Offline");
    const { code, body } = await visit(path(req));
    assert.equal(code, 200);
    return new Response(body, { status: code });
  }
  const caches = {
    async delete(name) { return versions.delete(name); },
    async open(name) {
      if (!versions.has(name)) versions.set(name, new Map());
      const files = versions.get(name);
      return {
        async put(req, response) { files.set(path(req), response); },
        async match(req) { return files.get(path(req))?.clone(); },
        async addAll(names) {
          for (const req of names.map(request)) await this.put(req, await fetch(req));
        },
      };
    },
    async match(req, { cacheName } = {}) {
      for (const [name, files] of versions) {
        if (cacheName && name !== cacheName) continue;
        if (files.has(path(req))) return files.get(path(req)).clone();
      }
    },
  };
  const page = request("/");
  const style = request("/style.css");
  for (const name of ["kit-shell-v8", "kit-shell-v10", "unrelated"]) {
    const old = await caches.open(name);
    await old.put(page, new Response("obsolete page"));
    await old.put(style, new Response("obsolete style"));
  }
  const self = {};
  const worker = await visit("/sw.js");
  assert.equal(worker.code, 200);
  runInNewContext(worker.body.toString(), { self, location: new URL(origin), URL, caches, fetch });
  const event = (handler, req) => new Promise(resolve => {
    handler({ request: req, waitUntil: resolve, respondWith: resolve });
  });
  await event(self.oninstall);
  await event(self.onactivate);
  const current = [...versions.values()].find(files => files.has("/app.js"));
  assert.ok(current?.has("/app.webmanifest"));
  assert.equal(await (await caches.match(page)).text(), "obsolete page");
  current.set("/", new Response("stale page"));
  const fresh = await fetch(page);
  assert.equal(await (await event(self.onfetch, page)).text(), await fresh.clone().text());
  const css = await fetch(style);
  offline = true;
  for (const [req, expected] of [[page, fresh], [style, css]]) {
    const got = await event(self.onfetch, req);
    assert.ok(got, "The current shell must remain available offline");
    assert.ok((await got.text()) === (await expected.text()), "Read only the current shell offline");
  }
  assert.equal(await versions.get("unrelated").get("/").text(), "obsolete page");
}
