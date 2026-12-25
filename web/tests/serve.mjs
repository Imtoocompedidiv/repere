// A static server that behaves as GitHub Pages does for what matters here: one range per request
// answered with 206, an ETag, ten minutes of cache, 404 for the rest.
//
//   node tests/serve.mjs <folder of an index> [port]

import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".txt": "text/plain", ".bin": "application/octet-stream" };
const dist = fileURLToPath(new URL("../dist/", import.meta.url));

/** `law` is the folder of the index, served as /repere/law/. `log` is called with each request
 *  and may refuse it by returning a status. */
export function serve(law, port, log = () => {}) {
  const server = createServer((request, response) => {
    const path = decodeURIComponent(new URL(request.url, "http://x").pathname);
    const inside = path.startsWith("/repere/") ? normalize(path.slice(8) || "index.html") : "..";
    const file = inside.startsWith("law") ? join(law, inside.slice(3)) : join(dist, inside);
    if (inside.startsWith("..") || !existsSync(file) || !statSync(file).isFile()) {
      response.writeHead(404).end();
      return;
    }
    const { size, mtimeMs } = statSync(file);
    const headers = { "Content-Type": TYPES[extname(file)] ?? "application/octet-stream", "Accept-Ranges": "bytes", "Cache-Control": "max-age=600", ETag: `"${size}-${Math.round(mtimeMs)}"` };
    const range = /^bytes=(\d+)-(\d+)$/.exec(request.headers.range ?? "");
    if (!range && request.headers["if-none-match"] === headers.ETag) {
      response.writeHead(304, headers).end();
      return;
    }
    const [start, end] = range ? [Number(range[1]), Math.min(Number(range[2]), size - 1)] : [0, size - 1];
    const refused = log(inside, end - start + 1);
    if (refused) {
      response.writeHead(refused).end();
      return;
    }
    if (range) headers["Content-Range"] = `bytes ${start}-${end}/${size}`;
    response.writeHead(range ? 206 : 200, { ...headers, "Content-Length": end - start + 1 });
    createReadStream(file, { start, end }).pipe(response);
  });
  return new Promise((resolve) => server.listen(port, "127.0.0.1", () => resolve(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [law, port = 5100] = process.argv.slice(2);
  await serve(law, Number(port));
  console.log(`http://localhost:${port}/repere/`);
}
