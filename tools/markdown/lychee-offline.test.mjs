// Proves that lychee, run with the repository's lychee.toml, makes no request to any site, and
// that it still finds a broken relative link and a broken heading anchor (D69).
//
// RFC 2119 keywords; the capitals are load-bearing.
// The proof MUST NOT touch the internet. It starts a server on the loopback address, which this
// test controls and counts, and it writes a Markdown file that links to it:
//
// - With lychee.toml, the server MUST see no request. That is the claim.
// - Without lychee.toml's `offline` and `scheme`, the server MUST see a request. That is the
//   control: it shows that a request would have been seen, so that a count of zero means
//   something. A control that sees nothing fails the test.
//
// Run it with `npm run test:md`, which needs the pinned lychee that
// `scripts/install-lychee.sh` installs.

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const config = join(root, "lychee.toml");
const lychee = execFileSync(join(root, "scripts/install-lychee.sh"), {
  encoding: "utf8",
  stdio: ["ignore", "pipe", "ignore"],
}).trim();

let server;
let port;
let requests = [];
let work;

before(async () => {
  server = createServer((request, response) => {
    requests.push(request.url);
    response.end("ok");
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  port = server.address().port;
  work = mkdtempSync(join(tmpdir(), "lychee-offline-"));
});

after(async () => {
  await new Promise((resolve) => server.close(resolve));
  rmSync(work, { recursive: true, force: true });
});

function run(args, cwd) {
  return new Promise((resolve) => {
    const child = spawn(lychee, args, { cwd, stdio: ["ignore", "pipe", "pipe"] });
    let output = "";
    child.stdout.on("data", (chunk) => (output += chunk));
    child.stderr.on("data", (chunk) => (output += chunk));
    child.on("close", (status) => resolve({ status, output }));
  });
}

function probeDirectory(name, markdown) {
  const dir = join(work, name);
  execFileSync("mkdir", ["-p", dir]);
  writeFileSync(join(dir, "probe.md"), markdown);
  return dir;
}

test("With lychee.toml, no request reaches a server it is told to check", async () => {
  const dir = probeDirectory(
    "claim",
    `# Probe\n\n[Local server](http://127.0.0.1:${port}/offline) and [a site](https://example.invalid/x).\n`,
  );
  requests = [];
  const { status, output } = await run(["--config", config, "probe.md"], dir);
  assert.equal(status, 0, output);
  assert.deepEqual(requests, [], "The server saw a request.");
});

test("The control, without offline mode, does reach the same server", async () => {
  const dir = probeDirectory("control", `# Probe\n\n[Local server](http://127.0.0.1:${port}/control)\n`);
  const bare = join(dir, "bare.toml");
  writeFileSync(bare, "no_progress = true\n");
  requests = [];
  const { output } = await run(["--config", bare, "probe.md"], dir);
  assert.ok(requests.includes("/control"), `The control saw no request: ${output}`);
});

test("lychee.toml finds a missing file and a missing anchor, and passes the good ones", async () => {
  const dir = probeDirectory("links", "# Links\n\n## A heading\n\n[Good](#a-heading)\n");
  writeFileSync(join(dir, "other.md"), "# Other\n\n## Real heading\n");
  writeFileSync(
    join(dir, "bad.md"),
    "# Bad\n\n[File](missing.md) [Anchor](other.md#no-such-heading) [Good](other.md#real-heading)\n",
  );
  const bad = await run(["--config", config, "bad.md", "other.md"], dir);
  assert.notEqual(bad.status, 0, bad.output);
  assert.match(bad.output, /missing\.md/u);
  assert.match(bad.output, /no-such-heading/u);
  assert.doesNotMatch(bad.output, /real-heading/u);
  const good = await run(["--config", config, "probe.md", "other.md"], dir);
  assert.equal(good.status, 0, good.output);
});
