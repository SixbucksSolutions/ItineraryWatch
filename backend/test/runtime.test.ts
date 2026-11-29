import { describe, expect, it } from "vitest";

describe("The test runtime", () => {
  it("Is workerd, not Node", () => {
    expect(navigator.userAgent).toBe("Cloudflare-Workers");
  });
});
