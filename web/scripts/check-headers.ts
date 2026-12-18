// Checks the build: `dist/_headers` gives every file in `dist/assets/`, and every font in
// `dist/fonts/`, its immutable rule, and each font's name carries its own hash (E0.8-T01-S01,
// E0.12-T02-S02). RFC 2119 keywords; the capitals are load-bearing.
//
// Run by Node's own type stripping, `node scripts/check-headers.ts`, after `npm run build`, in CI
// and in `npm run check`. It MUST fail when a hashed file would be served `no-cache`, or with
// `no-cache` joined to its year, so that a build that drifts from src/headers.ts is never
// deployed. It MUST also fail when a font's name does not start its SHA-256 as `fontNameHolds`
// reads it, since such a font would be cached for a year under a name a changed font could take.
// The comparisons are `filesNotImmutable` and `fontNameHolds`, which src/headers.test.ts tests.
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";

import {
  ASSETS_DIR,
  FONTS_DIR,
  filesNotImmutable,
  fontNameHolds,
  fontPaths,
} from "../src/headers.ts";

const dist = process.argv[2] ?? "dist";
const fontsDir = join(dist, FONTS_DIR);
const fonts = fontPaths(existsSync(fontsDir) ? readdirSync(fontsDir) : []);
const files = [
  ...readdirSync(join(dist, ASSETS_DIR)).map((name) => `${ASSETS_DIR}/${name}`),
  ...fonts,
];
const missing = filesNotImmutable(readFileSync(join(dist, "_headers"), "utf8"), files);
const misnamed = fonts.filter((path) => {
  const sha256 = createHash("sha256")
    .update(readFileSync(join(dist, path)))
    .digest("hex");
  return !fontNameHolds(path.slice(FONTS_DIR.length + 1), sha256);
});
if (files.length === 0) {
  console.error(`${dist}/${ASSETS_DIR}/ holds no file.`);
  process.exitCode = 1;
} else if (missing.length > 0) {
  console.error(`${dist}/_headers gives no immutable rule to: ${missing.join(", ")}.`);
  process.exitCode = 1;
} else if (misnamed.length > 0) {
  console.error(`The name of each of these fonts does not carry its hash: ${misnamed.join(", ")}.`);
  process.exitCode = 1;
} else {
  console.log(
    `${dist}/_headers gives each of the ${files.length} hashed files its rule, ${fonts.length} of them fonts named by their hash.`,
  );
}
