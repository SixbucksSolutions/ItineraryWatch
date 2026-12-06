// Checks the build: `dist/_headers` gives every file in `dist/assets/` its immutable rule
// (E0.8-T01-S01). RFC 2119 keywords; the capitals are load-bearing.
//
// Run by Node's own type stripping, `node scripts/check-headers.ts`, after `npm run build`, in CI
// and in `npm run check`. It MUST fail when a hashed file would be served `no-cache`, or with
// `no-cache` joined to its year, so that a build that drifts from src/headers.ts is never
// deployed. The comparison is `filesNotImmutable`, which src/headers.test.ts tests.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";

import { ASSETS_DIR, filesNotImmutable } from "../src/headers.ts";

const dist = process.argv[2] ?? "dist";
const files = readdirSync(join(dist, ASSETS_DIR)).map((name) => `${ASSETS_DIR}/${name}`);
const missing = filesNotImmutable(readFileSync(join(dist, "_headers"), "utf8"), files);
if (files.length === 0) {
  console.error(`${dist}/${ASSETS_DIR}/ holds no file.`);
  process.exitCode = 1;
} else if (missing.length > 0) {
  console.error(`${dist}/_headers gives no immutable rule to: ${missing.join(", ")}.`);
  process.exitCode = 1;
} else {
  console.log(`${dist}/_headers gives each of the ${files.length} hashed files its rule.`);
}
