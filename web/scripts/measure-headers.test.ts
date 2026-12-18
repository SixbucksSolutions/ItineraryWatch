import { describe, expect, it } from "vitest";

import { headersFile } from "../src/headers.ts";
import { headersFor, parseRules } from "./measure-headers.ts";

const INSTANCE = {
  domain: "example.com",
  apiOrigin: "https://api.example.com",
  clerkPublishableKey: "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k",
  clerkFrontendApiOrigin: "https://clerk.example.com",
};

const rules = parseRules(headersFile(INSTANCE, ["assets/index-abc.js"]));

describe("headersFor", () => {
  it("gives a path outside the hashed files the `/*` rule: no-cache and the security headers", () => {
    const headers = headersFor(rules, "/index.html");
    expect(headers.get("cache-control")).toBe("no-cache");
    expect(headers.get("content-security-policy")).toContain("connect-src https://api.example.com");
    expect(headers.get("x-frame-options")).toBe("DENY");
  });

  it("gives a hashed file the immutable rule alone, the `/*` one detached", () => {
    const headers = headersFor(rules, "/assets/index-abc.js");
    expect(headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(headers.get("x-frame-options")).toBe("DENY");
  });

  it("joins a header named twice, and refuses a pattern it does not read", () => {
    const text = "/*\n  X-One: a\n/p\n  X-One: b\n";
    expect(headersFor(parseRules(text), "/p").get("x-one")).toBe("a, b");
    expect(() => headersFor(parseRules("/a/*\n  X: y\n"), "/a/b")).toThrow("not one this module");
  });
});

describe("parseRules", () => {
  it("refuses a header line before any pattern", () => {
    expect(() => parseRules("  X: y\n")).toThrow("before any pattern");
  });
});
