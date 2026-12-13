import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { DEFAULT_WORKER_NAME, parseInstance } from "./instance.ts";
import {
  BASE_CONFIG,
  parseJsonc,
  routesFor,
  WORKER_CONFIG,
  workerConfig,
} from "./worker-config.ts";

const WEB = new URL("../", import.meta.url);
const BASE_TEXT = readFileSync(new URL(BASE_CONFIG, WEB), "utf8");
const EXAMPLE_TEXT = readFileSync(new URL("../instance.example.json", WEB), "utf8");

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
    const written = record(JSON.parse(workerConfig(BASE_TEXT, "example.com", DEFAULT_WORKER_NAME)));
    const base = record(parseJsonc(BASE_TEXT));
    expect(written["routes"]).toStrictEqual([{ pattern: "example.com", custom_domain: true }]);
    const { routes: _routes, ...rest } = written;
    expect(rest).toStrictEqual(base);
    const keys = Object.keys(written);
    expect(keys.indexOf("routes")).toBe(keys.indexOf("assets") + 1);
  });

  it("refuses a base that holds routes", () => {
    expect(() => workerConfig('{ "routes": [] }', "example.com", "x")).toThrow(
      "MUST NOT hold routes",
    );
  });

  it("refuses a base that is not an object", () => {
    expect(() => workerConfig("[]", "example.com", "x")).toThrow("is not a JSON object");
  });

  it("is, for instance.example.json with no webWorkerName, the text the build wrote before", () => {
    const checked = parseInstance(JSON.parse(EXAMPLE_TEXT));
    expect(checked.workerName).toBe("itinerarywatch-web");
    // What the build wrote before the name was a value: the base's entries, with the route after
    // `assets`, and the base's own `name`.
    const entries = Object.entries(record(parseJsonc(BASE_TEXT)));
    entries.splice(Object.keys(record(parseJsonc(BASE_TEXT))).indexOf("assets") + 1, 0, [
      "routes",
      [{ pattern: "example.com", custom_domain: true }],
    ]);
    expect(workerConfig(BASE_TEXT, checked.domain, checked.workerName)).toBe(
      `${JSON.stringify(Object.fromEntries(entries), null, 2)}\n`,
    );
  });

  it("writes a given name as the Worker's name, where the base's name stood", () => {
    const written = record(JSON.parse(workerConfig(BASE_TEXT, "example.com", "example-web")));
    expect(written["name"]).toBe("example-web");
    const keys = Object.keys(written);
    expect(keys[0]).toBe("$schema");
    expect(keys.indexOf("name")).toBe(Object.keys(record(parseJsonc(BASE_TEXT))).indexOf("name"));
    const { name: _name, ...rest } = written;
    const { name: _baseName, ...baseRest } = record(parseJsonc(BASE_TEXT));
    const { routes: _routes, ...restNoRoutes } = rest;
    expect(restNoRoutes).toStrictEqual(baseRest);
  });

  it("writes the name first when the base holds none", () => {
    const written = record(
      JSON.parse(workerConfig('{ "assets": {} }', "example.com", "example-web")),
    );
    expect(Object.keys(written)).toStrictEqual(["name", "assets", "routes"]);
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
