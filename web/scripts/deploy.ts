// Runs `wrangler deploy`, passing each line it prints through `redact` (E0.8-T01-S01, D92).
// RFC 2119 keywords; the capitals are load-bearing.
//
// `deploy.yml`'s web job runs it as `npm run deploy`, with `WRANGLER_LOG=warn`, so that wrangler
// prints only its warnings and errors, and never `whoami`'s account table, which it prints at its
// `log` level after a refused call (web/README.md). Its exit status is wrangler's, so a failed
// Cloudflare call fails the job; one it could not start fails it too. It MUST NOT print the
// environment, and passes wrangler no argument but `deploy` and `--config` with the configuration
// the build wrote, `wrangler.generated.json`, whose one route is the instance's domain
// (src/worker-config.ts, E0.9-T01-S01). `npm run check:worker` dry-runs the same file.
import { spawn } from "node:child_process";
import process from "node:process";
import { createInterface } from "node:readline";

import { WORKER_CONFIG } from "../src/worker-config.ts";
import { redact } from "./redact.ts";

const wrangler = spawn("node_modules/.bin/wrangler", ["deploy", "--config", WORKER_CONFIG], {
  stdio: ["ignore", "pipe", "pipe"],
});
for (const [from, to] of [
  [wrangler.stdout, process.stdout],
  [wrangler.stderr, process.stderr],
] as const) {
  createInterface({ input: from, crlfDelay: Number.POSITIVE_INFINITY }).on("line", (line) => {
    to.write(`${redact(line)}\n`);
  });
}
wrangler.on("error", () => {
  console.error("wrangler deploy could not be started.");
  process.exitCode = 1;
});
wrangler.on("close", (code) => {
  if (code !== 0) {
    console.error(`wrangler deploy failed, with exit status ${String(code)}.`);
  }
  process.exitCode = code ?? 1;
});
