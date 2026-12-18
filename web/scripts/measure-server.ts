// The static server for the local build (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are
// load-bearing. **It is not `vite preview`**: it serves `dist/` as the Worker's static assets do.
//
// - **Every response carries the headers `dist/_headers` gives its path** (`measure-headers.ts`):
//   `no-cache` on `index.html` and on every path the build does not hold, `immutable` on the hashed
//   files, and the security headers.
// - **A path the build does not hold is answered `index.html` with a 200 when it is a navigation**,
//   as `wrangler.jsonc`'s `not_found_handling: single-page-application` does for a request whose
//   `Sec-Fetch-Mode` is `navigate` (<https://developers.cloudflare.com/workers/static-assets/routing/single-page-application/>),
//   and a 404 for any other request, such as a favicon.
// - **A response carries an `ETag`, and a request for it with `If-None-Match` is answered `304`**,
//   so that a `no-cache` file is revalidated, as it is live.
// - **Text is compressed as the request accepts**, brotli or gzip, so that the bytes loaded are
//   close to what the live site sends. Cloudflare's own encoder and quality are not known here.
import { createHash } from "node:crypto";
import { readFile, stat } from "node:fs/promises";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { extname, join, normalize } from "node:path";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

import { headersFor, parseRules, type Rule } from "./measure-headers.ts";

const TYPES: Readonly<Record<string, string>> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
};

/** A running server. */
export interface Served {
  /** Its origin, such as `http://127.0.0.1:41000`. */
  readonly origin: string;
  readonly close: () => Promise<void>;
}

interface Held {
  readonly type: string;
  readonly body: Buffer;
  readonly etag: string;
}

/** The file for `pathname` under `dist`, or `undefined` when the build holds none. */
async function fileFor(dist: string, pathname: string): Promise<Held | undefined> {
  const clean = normalize(decodeURIComponent(pathname)).replace(/^(?:\.\.[/\\])+/u, "");
  const target = join(dist, clean === "/" ? "index.html" : clean);
  if (!target.startsWith(dist)) {
    return undefined;
  }
  try {
    if (!(await stat(target)).isFile()) {
      return undefined;
    }
    const body = await readFile(target);
    const etag = `"${createHash("sha256").update(body).digest("hex").slice(0, 16)}"`;
    return { type: TYPES[extname(target)] ?? "application/octet-stream", body, etag };
  } catch {
    return undefined;
  }
}

function encode(
  body: Buffer,
  accept: string,
): { readonly body: Buffer; readonly encoding?: string } {
  if (/\bbr\b/u.test(accept)) {
    const params = { [constants.BROTLI_PARAM_QUALITY]: 5 };
    return { body: brotliCompressSync(body, { params }), encoding: "br" };
  }
  if (/\bgzip\b/u.test(accept)) {
    return { body: gzipSync(body), encoding: "gzip" };
  }
  return { body };
}

interface Site {
  readonly root: string;
  readonly rules: readonly Rule[];
  readonly index: Held;
}

/** Answer `request` as the Worker's static assets would. */
async function answer(
  site: Site,
  request: IncomingMessage,
  response: ServerResponse,
): Promise<void> {
  const { pathname } = new URL(request.url ?? "/", "http://localhost");
  const own = await fileFor(site.root, pathname);
  const navigation = request.headers["sec-fetch-mode"] === "navigate";
  const held = own ?? (navigation ? site.index : undefined);
  if (held === undefined) {
    response.writeHead(404, { "cache-control": "no-cache" }).end();
    return;
  }
  const headers: Record<string, string> = Object.fromEntries(headersFor(site.rules, pathname));
  headers["etag"] = held.etag;
  if (request.headers["if-none-match"] === held.etag) {
    response.writeHead(304, headers).end();
    return;
  }
  headers["content-type"] = held.type;
  const compressible = /^(?:text\/|application\/json|image\/svg)/u.test(held.type);
  const accept = request.headers["accept-encoding"] ?? "";
  const { body, encoding } = compressible ? encode(held.body, accept) : { body: held.body };
  if (encoding !== undefined) {
    headers["content-encoding"] = encoding;
    headers["vary"] = "Accept-Encoding";
  }
  headers["content-length"] = String(body.length);
  response.writeHead(200, headers).end(request.method === "HEAD" ? undefined : body);
}

/** Serve `dist`, a build's output folder, on a free port of the loopback address. */
export async function serveDist(dist: string): Promise<Served> {
  const root = normalize(dist);
  const index = await fileFor(root, "/index.html");
  if (index === undefined) {
    throw new Error(`${root} holds no index.html.`);
  }
  const site: Site = {
    root,
    rules: parseRules(await readFile(join(root, "_headers"), "utf8")),
    index,
  };
  const server: Server = createServer((request, response) => {
    answer(site, request, response).catch(() => {
      response.writeHead(500).end();
    });
  });
  await new Promise<void>((resolve) => {
    server.listen(0, "127.0.0.1", resolve);
  });
  const address = server.address();
  if (typeof address !== "object" || address === null) {
    throw new Error("The server has no port.");
  }
  return {
    origin: `http://127.0.0.1:${String(address.port)}`,
    close: () =>
      new Promise<void>((resolve) => {
        server.close(() => {
          resolve();
        });
        server.closeAllConnections();
      }),
  };
}
