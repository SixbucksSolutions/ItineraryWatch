import { describe, expect, it } from "vitest";

import { contentSecurityPolicy } from "../src/headers.ts";
import { originsFromCsp } from "./measure-origins.ts";

describe("originsFromCsp", () => {
  it("reads the API's origin and Clerk's from the policy the app's own build writes", () => {
    const csp = contentSecurityPolicy({
      domain: "example.com",
      apiOrigin: "https://api.example.com",
      clerkPublishableKey: "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k",
      clerkFrontendApiOrigin: "https://clerk.example.com",
    });
    expect(originsFromCsp(csp)).toEqual({
      api: "https://api.example.com",
      clerk: "https://clerk.example.com",
    });
  });

  it("refuses a policy of another shape", () => {
    expect(() => originsFromCsp("default-src 'none'")).toThrow("connect-src");
    expect(() => originsFromCsp("connect-src https://a.example.com")).toThrow("connect-src");
    expect(() =>
      originsFromCsp("connect-src https://a.example.com https://b.example.com 'self'"),
    ).toThrow("connect-src");
    expect(() => originsFromCsp("connect-src 'self' https://b.example.com")).toThrow("connect-src");
  });
});
