import { describe, expect, it } from "vitest";
import { NO_RESPONSE, httpFacts } from "../src/probe/report";

describe("httpFacts", () => {
  it("Records the status, server, content-type, cf-cache-status and age of a response", () => {
    const response = new Response("{}", {
      status: 301,
      headers: {
        server: "cloudflare",
        "content-type": "application/json",
        "cf-cache-status": "HIT",
        age: "1234",
      },
    });
    expect(httpFacts(response)).toEqual({
      status: 301,
      server: "cloudflare",
      contentType: "application/json",
      cacheStatus: "HIT",
      age: "1234",
    });
  });

  it("Records null for cf-cache-status and age when the response has neither", () => {
    const facts = httpFacts(new Response("{}", { status: 200 }));
    expect(facts.cacheStatus).toBeNull();
    expect(facts.age).toBeNull();
  });

  it("Has null cache facts when no response came back", () => {
    expect(NO_RESPONSE).toEqual({
      status: null,
      server: null,
      contentType: null,
      cacheStatus: null,
      age: null,
    });
  });
});
