// The local build `measure.ts` measures (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are
// load-bearing.
//
// - **It is built with `instance.example.json`'s values, but for Clerk's publishable key**, which
//   is `pk_live_` and the base64 of the example's Frontend API host and `$`, derived here at run
//   time (`livePublishableKey`), so that Clerk's library takes its production path, as it does
//   live, and not a development instance's (which adds a dev-browser handshake). **The key is made
//   up from `clerk.example.com`: it names no real Clerk instance, and nothing of it is committed.**
// - **It is built into a folder of its own**, never `dist/`, so that measuring changes no tracked
//   file and leaves `dist/` as the last `npm run build` left it.
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import process from "node:process";

import { INSTANCE_VARIABLE, parseInstance } from "../src/instance.ts";

/** The production publishable key for `frontendApiOrigin`: `pk_live_` and base64 of its host and `$`. */
export function livePublishableKey(frontendApiOrigin: string): string {
  const { host } = new URL(frontendApiOrigin);
  return `pk_live_${Buffer.from(`${host}$`).toString("base64")}`;
}

function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `example`, the instance's values as JSON text, with a `pk_live_` key for its Frontend API. */
export function localInstance(example: string): string {
  const values: unknown = JSON.parse(example);
  const origin = isRecord(values) ? values["clerkFrontendApiOrigin"] : undefined;
  if (!isRecord(values) || typeof origin !== "string") {
    throw new TypeError("The example instance has no clerkFrontendApiOrigin.");
  }
  const instance = JSON.stringify({ ...values, clerkPublishableKey: livePublishableKey(origin) });
  // The build refuses a key that names another Frontend API than the origin: so does this.
  parseInstance(JSON.parse(instance));
  return instance;
}

/** Builds the web app in `webRoot` into `outDir` with `example`, `instance.example.json`'s text. */
export async function buildLocal(webRoot: string, example: string, outDir: string): Promise<void> {
  const vite = join(webRoot, "node_modules", "vite", "bin", "vite.js");
  const child = spawn(
    process.execPath,
    [vite, "build", "--outDir", outDir, "--emptyOutDir", "--logLevel", "warn"],
    {
      cwd: webRoot,
      env: { ...process.env, [INSTANCE_VARIABLE]: localInstance(example) },
      stdio: ["ignore", "inherit", "inherit"],
    },
  );
  const code = await new Promise<number | null>((resolve) => {
    child.on("close", resolve);
  });
  if (code !== 0) {
    throw new Error(`vite build failed, with exit status ${String(code)}.`);
  }
  await readFile(join(outDir, "index.html"));
}
