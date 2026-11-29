import { exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

const BASE = "https://itinerarywatch.example";

function call(path: string, init?: RequestInit): Promise<Response> {
  return exports.default.fetch(new Request(`${BASE}${path}`, init));
}

describe("GET /health", () => {
  it("Answers 200 with a JSON status of ok", async () => {
    const response = await call("/health");

    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(await response.json()).toEqual({ status: "ok" });
  });

  it("Answers HEAD with 200 and no body", async () => {
    const response = await call("/health", { method: "HEAD" });

    expect(response.status).toBe(200);
    expect(await response.text()).toBe("");
  });
});

describe("Other methods on /health", () => {
  it.each(["POST", "PUT", "PATCH", "DELETE"])(
    "Answers %s with 405 and an Allow header",
    async (method) => {
      const response = await call("/health", { method });

      expect(response.status).toBe(405);
      expect(response.headers.get("allow")).toBe("GET, HEAD");
      expect(response.headers.get("content-type")).toBe("application/json");
      expect(await response.json()).toEqual({ error: "method_not_allowed" });
    },
  );
});

describe("Any other path", () => {
  it.each(["/", "/healthz", "/health/", "/api/watches"])("Answers %s with 404", async (path) => {
    const response = await call(path);

    expect(response.status).toBe(404);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(await response.json()).toEqual({ error: "not_found" });
  });
});
