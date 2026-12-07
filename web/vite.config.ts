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
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { type ConfigEnv, loadEnv, type Plugin } from "vite";
import { defineConfig } from "vitest/config";

import { ASSETS_DIR, headersFile } from "./src/headers.ts";
import { type Instance, INSTANCE_VARIABLE, readInstance } from "./src/instance.ts";

/** Writes Cloudflare's `_headers` into the build output. */
function cloudflareHeaders(instance: Instance): Plugin {
  return {
    name: "itinerarywatch-cloudflare-headers",
    apply: "build",
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Rollup's hook types.
    generateBundle(_options, bundle) {
      const hashed = Object.keys(bundle).filter((path) => path.startsWith(`${ASSETS_DIR}/`));
      this.emitFile({ type: "asset", fileName: "_headers", source: headersFile(instance, hashed) });
    },
  };
}

export default defineConfig(({ mode }: Readonly<ConfigEnv>) => {
  // `loadEnv` gives the process's variables with this prefix, and Vite exposes none of them to the
  // page: only `VITE_` variables reach `import.meta.env`.
  const instance =
    mode === "test"
      ? undefined
      : readInstance(loadEnv(mode, ".", INSTANCE_VARIABLE)[INSTANCE_VARIABLE]);
  return {
    // No `svelte.config.*` file: the plugin's defaults are used, and none is a `.js` file.
    plugins: [
      svelte({ configFile: false }),
      ...(instance === undefined ? [] : [cloudflareHeaders(instance)]),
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
