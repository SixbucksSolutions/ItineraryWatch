import { describe, expect, it } from "vitest";

import { encodeSegment, sailingPath } from "./sailing-path.ts";

describe("encodeSegment", () => {
  it("leaves RFC 3986's unreserved characters as they are", () => {
    expect(encodeSegment("AZaz09-._~")).toBe("AZaz09-._~");
  });

  it("encodes a space, and every reserved character, as uppercase hexadecimal", () => {
    expect(encodeSegment("Celebrity Eclipse")).toBe("Celebrity%20Eclipse");
    expect(encodeSegment("!'()*")).toBe("%21%27%28%29%2A");
    expect(encodeSegment("a/b?c#d%e|f")).toBe("a%2Fb%3Fc%23d%25e%7Cf");
  });

  it("encodes each UTF-8 byte of a character outside ASCII", () => {
    expect(encodeSegment("Rosé")).toBe("Ros%C3%A9");
  });

  it("is undone by decodeURIComponent, as the router decodes a path", () => {
    const names = ["Norwegian Jewel", "Rosé (II)*", "a/b%c", "Pride of America"];
    for (const name of names) {
      expect(decodeURIComponent(encodeSegment(name))).toBe(name);
    }
  });
});

describe("sailingPath", () => {
  it("names the sailing's page with its ship as one segment", () => {
    expect(sailingPath("celebrity", "Celebrity Eclipse", "2028-01-17")).toBe(
      "/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
    );
  });
});
