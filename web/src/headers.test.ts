import { describe, expect, it } from "vitest";

import {
  contentSecurityPolicy,
  filesNotImmutable,
  fontNameHolds,
  fontPaths,
  headersFile,
  MAX_RULES,
} from "./headers.ts";
import type { Instance } from "./instance.ts";

const INSTANCE: Instance = {
  domain: "example.com",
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

  it("allows connections to the configured API and Clerk's Frontend API alone", () => {
    expect(directives.get("connect-src")).toBe("https://api.example.com https://clerk.example.com");
  });

  it("allows only the app's own scripts, styles, images and fonts, with nothing inline", () => {
    expect(directives.get("default-src")).toBe("'none'");
    expect(directives.get("script-src")).toBe("'self'");
    expect(directives.get("style-src")).toBe("'self'");
    expect(directives.get("img-src")).toBe("'self'");
    expect(directives.get("font-src")).toBe("'self'");
    expect(policy).not.toContain("unsafe");
    expect(policy).not.toContain("data:");
    expect(policy).not.toContain("*");
  });

  it("allows workers from blob: URLs alone, for Clerk's session timers", () => {
    expect(directives.get("worker-src")).toBe("blob:");
  });

  it("names Clerk's Frontend API in connect-src only", () => {
    const naming = [...directives.keys()].filter(
      (name) => directives.get(name)?.includes("clerk") === true,
    );
    expect(naming).toEqual(["connect-src"]);
  });

  it("allows nothing that only Clerk's UI components or its CAPTCHA need", () => {
    expect(directives.has("frame-src")).toBe(false);
    expect(policy).not.toContain("challenges.cloudflare.com");
    expect(policy).not.toContain("protect.clerk.com");
    expect(policy).not.toContain("img.clerk.com");
  });

  it("takes both origins from the instance, never a fixed host", () => {
    const other = contentSecurityPolicy({
      domain: "other.example",
      apiOrigin: "https://api.other.example",
      clerkPublishableKey: `pk_test_${btoa("clerk.other.example$")}`,
      clerkFrontendApiOrigin: "https://clerk.other.example",
    });
    expect(other).toContain("connect-src https://api.other.example https://clerk.other.example");
    expect(other).not.toContain("example.com");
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
    "fonts/",
    "fonts/sub/x.woff2",
    "fonts/*",
    "public/fonts/x.woff2",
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

describe("fonts", () => {
  const font = "fonts/InterVariable-693b77d4f32ee9b8.woff2";
  const found = rules(headersFile(INSTANCE, [...HASHED, font]));

  it("gives a font under /fonts/ its own immutable rule, and no wildcard", () => {
    expect(found.get(`/${font}`)).toEqual(IMMUTABLE);
    expect(found.has("/fonts/*")).toBe(false);
  });

  it("takes only the .woff2 files of the fonts' folder", () => {
    expect(fontPaths(["InterVariable-693b77d4f32ee9b8.woff2", "Inter-LICENSE.txt"])).toEqual([
      font,
    ]);
  });

  const sha256 = "693b77d4f32ee9b8bfc995589b5fad5e99adf2832738661f5402f9978429a8e3";

  it("accepts a font's name that starts its SHA-256", () => {
    expect(fontNameHolds("InterVariable-693b77d4f32ee9b8.woff2", sha256)).toBe(true);
    expect(fontNameHolds("InterVariable-693b77d4f32ee9b8.woff2", sha256.toUpperCase())).toBe(true);
  });

  it.each([
    "InterVariable-693b77d4f32ee9b9.woff2",
    "InterVariable-693b77d4f32ee9b.woff2",
    "InterVariable-693B77D4F32EE9B8.woff2",
    "InterVariable.woff2",
    "InterVariable-693b77d4f32ee9b8.woff",
    "Inter-Variable-693b77d4f32ee9b8.woff2",
  ])("refuses %j for that font", (name) => {
    expect(fontNameHolds(name, sha256)).toBe(false);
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
