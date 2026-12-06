import { describe, expect, it } from "vitest";

import { contentSecurityPolicy, filesNotImmutable, headersFile, MAX_RULES } from "./headers.ts";
import type { Instance } from "./instance.ts";

const INSTANCE: Instance = {
  apiOrigin: "https://api.example.com",
  clerkPublishableKey: `pk_test_${btoa("clerk.example.com$")}`,
  clerkFrontendApiOrigin: "https://clerk.example.com",
};

function rules(text: string): Map<string, string[]> {
  const found = new Map<string, string[]>();
  let current: string[] | undefined;
  for (const line of text.split("\n")) {
    if (line.startsWith("  ")) {
      current?.push(line.trim());
    } else if (line !== "" && !line.startsWith("#")) {
      current = [];
      found.set(line, current);
    }
  }
  return found;
}

describe("contentSecurityPolicy", () => {
  const policy = contentSecurityPolicy(INSTANCE);
  const directives = new Map(
    policy.split("; ").map((directive) => {
      const [name = "", ...values] = directive.split(" ");
      return [name, values.join(" ")];
    }),
  );

  it("allows connections to the configured API alone", () => {
    expect(directives.get("connect-src")).toBe("https://api.example.com");
  });

  it("allows only the app's own scripts and styles, with nothing inline", () => {
    expect(directives.get("default-src")).toBe("'none'");
    expect(directives.get("script-src")).toBe("'self'");
    expect(directives.get("style-src")).toBe("'self'");
    expect(policy).not.toContain("unsafe");
    expect(policy).not.toContain("data:");
    expect(policy).not.toContain("*");
  });

  it("does not allow Clerk's Frontend API before sign-in is built", () => {
    expect(policy).not.toContain("clerk");
  });

  it("refuses framing, base and form targets", () => {
    expect(directives.get("frame-ancestors")).toBe("'none'");
    expect(directives.get("base-uri")).toBe("'none'");
    expect(directives.get("form-action")).toBe("'none'");
  });
});

const HASHED = ["assets/index-CnhVtZNy.js", "assets/index-D4lHNyBQ.css"];
const IMMUTABLE = ["! Cache-Control", "Cache-Control: public, max-age=31536000, immutable"];

describe("headersFile", () => {
  const found = rules(headersFile(INSTANCE, HASHED));

  it("has a rule for every path, then one for each hashed file, and no wildcard for them", () => {
    expect([...found.keys()]).toEqual([
      "/*",
      "/assets/index-CnhVtZNy.js",
      "/assets/index-D4lHNyBQ.css",
    ]);
  });

  it("makes every page no-cache, with the security headers", () => {
    expect(found.get("/*")).toEqual(
      expect.arrayContaining([
        "Cache-Control: no-cache",
        `Content-Security-Policy: ${contentSecurityPolicy(INSTANCE)}`,
        "X-Content-Type-Options: nosniff",
        "X-Frame-Options: DENY",
        "Referrer-Policy: no-referrer",
      ]),
    );
  });

  it.each(HASHED)("makes %s immutable for a year, replacing no-cache, not joining it", (path) => {
    expect(found.get(`/${path}`)).toEqual(IMMUTABLE);
  });

  it("leaves a path the build does not hold no-cache, such as an old build's script", () => {
    expect(found.has("/assets/*")).toBe(false);
    expect(found.has("/assets/index-OldHash1.js")).toBe(false);
  });

  it.each([
    "index.html",
    "assets/*",
    "assets/:name",
    "assets/sub/x.js",
    "/assets/x.js",
    "../x.js",
    "assets/.",
    "assets/..",
    "assets/.hidden",
    "assets/",
  ])("refuses %j as a hashed file", (path) => {
    expect(() => headersFile(INSTANCE, [path])).toThrow(path);
  });

  it("refuses more hashed files than Cloudflare's rules allow", () => {
    const many = Array.from({ length: MAX_RULES }, (_, index) => `assets/file-${index}.js`);
    expect(() => headersFile(INSTANCE, many.slice(1))).not.toThrow();
    expect(() => headersFile(INSTANCE, many)).toThrow("100 rules");
  });

  it("keeps each line within Cloudflare's 2,000 characters", () => {
    const lines = headersFile(INSTANCE, HASHED).split("\n");
    expect(Math.max(...lines.map((line) => line.length))).toBeLessThanOrEqual(2000);
  });
});

describe("filesNotImmutable", () => {
  const headers = headersFile(INSTANCE, HASHED);

  it("finds none missing when every hashed file has its rule", () => {
    expect(filesNotImmutable(headers, HASHED)).toEqual([]);
  });

  it("finds a hashed file the headers give no rule", () => {
    const extra = "assets/index-Extra123.js";
    expect(filesNotImmutable(headers, [...HASHED, extra])).toEqual([extra]);
  });

  it("finds a hashed file whose rule does not detach no-cache", () => {
    const joined = headers.replace("  ! Cache-Control\n", "");
    expect(filesNotImmutable(joined, HASHED)).toEqual([HASHED[0]]);
  });

  it("finds every file when the headers are empty", () => {
    expect(filesNotImmutable("", HASHED)).toEqual(HASHED);
  });
});
