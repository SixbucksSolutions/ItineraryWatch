// Vite's and Vitest's configuration for the web app (E0.8-T01-S01, E0.9-T01-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// The build writes `dist/`, which `wrangler.jsonc` serves as the Worker's assets: `index.html`, the
// hashed scripts and styles under `dist/assets/`, and `_headers`, which this file writes
// (src/headers.ts), so that the Content Security Policy names the configured API.
//
// The instance's values come from the environment variable `ITINERARYWATCH_INSTANCE`, a JSON object
// (D147, 6): `deploy.yml` sets it from the repository variable of the same name, and CI and a
// developer set it from `instance.example.json`. **A build or a dev server MUST stop when it is not
// set, or a value the app reads is missing or malformed, naming it** (src/instance.ts). The checked
// values are written into the bundle as `ITINERARYWATCH_WEB_INSTANCE` (src/configured.ts). Vitest,
// whose mode is `test`, reads no instance: the tests give their own.
//
// The build also writes the Worker's configuration, `wrangler.generated.json`, from
// `wrangler.jsonc`, the instance's `domain`, the Worker's one route, and its `webWorkerName`, the
// Worker's name (src/worker-config.ts), beside `wrangler.jsonc` and never into `dist/`. The name is
// the deploy's: it is kept out of the bundle.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { svelte } from "@sveltejs/vite-plugin-svelte";
import { type ConfigEnv, loadEnv, type Plugin } from "vite";
import { defineConfig } from "vitest/config";

import { ASSETS_DIR, FONTS_DIR, fontPaths, headersFile } from "./src/headers.ts";
import { appPart, type Instance, INSTANCE_VARIABLE, readInstance } from "./src/instance.ts";
import { BASE_CONFIG, WORKER_CONFIG, workerConfig } from "./src/worker-config.ts";

/**
 * Writes Cloudflare's `_headers` into the build output, with a rule for each hashed file the build
 * wrote and for each font `public/` holds, which Vite copies as it is (src/headers.ts).
 */
function cloudflareHeaders(instance: Instance): Plugin {
  let fonts = "";
  return {
    name: "itinerarywatch-cloudflare-headers",
    apply: "build",
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Vite's hook types.
    configResolved(config) {
      fonts = join(config.publicDir, FONTS_DIR);
    },
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Rollup's hook types.
    generateBundle(_options, bundle) {
      const hashed = [
        ...Object.keys(bundle).filter((path) => path.startsWith(`${ASSETS_DIR}/`)),
        ...fontPaths(existsSync(fonts) ? readdirSync(fonts) : []),
      ];
      this.emitFile({ type: "asset", fileName: "_headers", source: headersFile(instance, hashed) });
    },
  };
}

/** Writes the Worker's configuration, with the instance's domain as its one route and its name. */
function workerConfiguration(instance: Instance, workerName: string): Plugin {
  let root = ".";
  return {
    name: "itinerarywatch-worker-config",
    apply: "build",
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Vite's hook types.
    configResolved(config) {
      ({ root } = config);
    },
    closeBundle() {
      const base = readFileSync(join(root, BASE_CONFIG), "utf8");
      writeFileSync(join(root, WORKER_CONFIG), workerConfig(base, instance.domain, workerName));
    },
  };
}

export default defineConfig(({ mode }: Readonly<ConfigEnv>) => {
  // `loadEnv` gives the process's variables with this prefix, and Vite exposes none of them to the
  // page: only `VITE_` variables reach `import.meta.env`.
  const checked =
    mode === "test"
      ? undefined
      : readInstance(loadEnv(mode, ".", INSTANCE_VARIABLE)[INSTANCE_VARIABLE]);
  // The Worker's name is the deploy's, so the bundle and `_headers` hold the app's part alone.
  const instance = checked === undefined ? undefined : appPart(checked);
  return {
    // No `svelte.config.*` file: the plugin's defaults are used, and none is a `.js` file.
    plugins: [
      svelte({ configFile: false }),
      ...(checked === undefined || instance === undefined
        ? []
        : [cloudflareHeaders(instance), workerConfiguration(instance, checked.workerName)]),
    ],
    define: instance === undefined ? {} : { ITINERARYWATCH_WEB_INSTANCE: JSON.stringify(instance) },
    build: {
      assetsDir: ASSETS_DIR,
      // No inline asset: the Content Security Policy allows no `data:` URL.
      assetsInlineLimit: 0,
      // The Worker serves `dist/` whole, and no source map is published.
      sourcemap: false,
    },
    test: {
      include: ["src/**/*.test.ts", "scripts/**/*.test.ts"],
      environment: "node",
    },
  };
});
