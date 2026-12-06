// Vite's and Vitest's configuration for the web app (E0.8-T01-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// The build writes `dist/`, which `wrangler.jsonc` serves as the Worker's assets: `index.html`, the
// hashed scripts and styles under `dist/assets/`, and `_headers`, which this file writes from
// `instance.json` (src/headers.ts), so that the Content Security Policy names the configured API.
import { svelte } from "@sveltejs/vite-plugin-svelte";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

import { ASSETS_DIR, headersFile } from "./src/headers.ts";
import { instance } from "./src/instance.ts";

/** Writes Cloudflare's `_headers` into the build output. */
function cloudflareHeaders(): Plugin {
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

export default defineConfig({
  // No `svelte.config.*` file: the plugin's defaults are used, and none is a `.js` file.
  plugins: [svelte({ configFile: false }), cloudflareHeaders()],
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
});
