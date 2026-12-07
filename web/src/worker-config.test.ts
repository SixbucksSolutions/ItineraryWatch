import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  BASE_CONFIG,
  parseJsonc,
  routesFor,
  WORKER_CONFIG,
  workerConfig,
} from "./worker-config.ts";

const WEB = new URL("../", import.meta.url);
const BASE_TEXT = readFileSync(new URL(BASE_CONFIG, WEB), "utf8");

function record(value: unknown): Readonly<Record<string, unknown>> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("Not a JSON object.");
  }
  return Object.fromEntries(Object.entries(value));
}

describe("routesFor", () => {
  it("is exactly one route, the domain as a custom domain", () => {
    expect(routesFor("example.com")).toStrictEqual([
      { pattern: "example.com", custom_domain: true },
    ]);
  });
});

describe("the committed wrangler.jsonc", () => {
  it("holds no routes, so no instance's domain", () => {
    expect(Object.keys(record(parseJsonc(BASE_TEXT)))).not.toContain("routes");
    expect(BASE_TEXT).not.toMatch(/"routes"/u);
  });

  it("serves dist/ and only on the custom domain", () => {
    expect(record(parseJsonc(BASE_TEXT))).toMatchObject({
      name: "itinerarywatch-web",
      assets: { directory: "./dist", not_found_handling: "single-page-application" },
      workers_dev: false,
      preview_urls: false,
    });
  });
});

describe("workerConfig", () => {
  it("is the committed configuration with the one route for the domain, after assets", () => {
    const written = record(JSON.parse(workerConfig(BASE_TEXT, "example.com")));
    const base = record(parseJsonc(BASE_TEXT));
    expect(written["routes"]).toStrictEqual([{ pattern: "example.com", custom_domain: true }]);
    const { routes: _routes, ...rest } = written;
    expect(rest).toStrictEqual(base);
    const keys = Object.keys(written);
    expect(keys.indexOf("routes")).toBe(keys.indexOf("assets") + 1);
  });

  it("refuses a base that holds routes", () => {
    expect(() => workerConfig('{ "routes": [] }', "example.com")).toThrow("MUST NOT hold routes");
  });

  it("refuses a base that is not an object", () => {
    expect(() => workerConfig("[]", "example.com")).toThrow("is not a JSON object");
  });
});

describe("parseJsonc", () => {
  it("drops comments and trailing commas, and keeps // inside a string", () => {
    const text = '// head\n{\n  "a": "https://x.example", /* b */\n  "c": [1, 2,],\n}\n';
    expect(parseJsonc(text)).toStrictEqual({ a: "https://x.example", c: [1, 2] });
  });

  it("keeps an escaped quote inside a string", () => {
    expect(parseJsonc('{ "a": "say \\"hi\\", }" }')).toStrictEqual({ a: 'say "hi", }' });
  });

  it("refuses an unclosed comment or string", () => {
    expect(() => parseJsonc("{ /* open")).toThrow("not closed");
    expect(() => parseJsonc('{ "a')).toThrow("not closed");
  });
});

describe("the written configuration's path", () => {
  it("is not one wrangler finds by itself, and is not in dist/", () => {
    expect(["wrangler.json", "wrangler.jsonc", "wrangler.toml"]).not.toContain(WORKER_CONFIG);
    expect(WORKER_CONFIG).not.toMatch(/^dist\//u);
  });

  it("is the one the dry run reads", () => {
    const scripts = record(
      record(JSON.parse(readFileSync(new URL("package.json", WEB), "utf8")))["scripts"],
    );
    expect(scripts["check:worker"]).toBe(`wrangler deploy --dry-run --config ${WORKER_CONFIG}`);
  });
});
