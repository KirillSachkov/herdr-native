// An existing companion checkout serves its own assets on loopback.
import { once } from "node:events";
import assert from "node:assert/strict";
import { get } from "node:http";
import { createServer } from "node:net";
import { pathToFileURL } from "node:url";
import { writeFileSync } from "node:fs";

const { hub } = await import(pathToFileURL(process.argv[2]));
async function bind(server, port = 0) {
  server.listen(port, "127.0.0.1");
  await once(server, "listening");
  return server.address().port;
}

const probe = createServer();
const port = await bind(probe);
await new Promise(resolve => probe.close(resolve));
const origin = "http://127.0.0.1:" + port;
const { site, uplink } = hub(origin);
await bind(site, port);
const up = await bind(uplink);

function read(path, host = new URL(origin).host) {
  return new Promise((resolve, reject) => {
    const request = get(origin + path, { headers: { host } }, res => {
      const chunks = [];
      res.on("data", chunk => chunks.push(chunk));
      res.on("error", reject);
      res.on("end", () => resolve({
        status: res.statusCode, headers: res.headers, data: Buffer.concat(chunks)
      }));
    });
    request.on("error", reject);
  });
}

const page = await read("/");
assert.equal(page.status, 200);
assert.equal(page.headers["referrer-policy"], "no-referrer");
assert.equal(page.headers["x-content-type-options"], "nosniff");
const csp = page.headers["content-security-policy"].split(/;\s*/);
for (const rule of ["default-src 'self'", "frame-ancestors 'none'", "form-action 'none'",
                    "base-uri 'none'", "connect-src 'self' " + origin.replace("http:", "ws:")]) {
  assert.ok(csp.includes(rule));
}
assert.equal((await read("/", "shop.test")).status, 404);
assert.equal((await read("/missing")).status, 404);
const manifest = JSON.parse((await read("/app.webmanifest")).data);
assert.equal(manifest.display, "standalone");
assert.equal(manifest.start_url, "/");
for (const size of [192, 512]) {
  const icon = manifest.icons.find(x => x.sizes === size + "x" + size);
  assert.equal(icon.type, "image/png");
  assert.equal(icon.src, "/" + size + ".png");
  const { data } = await read(icon.src);
  assert.equal(data.readUInt32BE(16), size);
  assert.equal(data.readUInt32BE(20), size);
}
writeFileSync(process.argv[3], JSON.stringify({ origin, port, up }), {mode:0o600});
