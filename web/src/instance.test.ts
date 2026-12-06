import { describe, expect, it } from "vitest";

import raw from "../instance.json" with { type: "json" };
import { instance, InstanceError, parseInstance } from "./instance.ts";

const GOOD = {
  apiOrigin: "https://api.example.com",
  clerkPublishableKey: `pk_test_${btoa("clerk.example.com$")}`,
  clerkFrontendApiOrigin: "https://clerk.example.com",
};

describe("instance.json", () => {
  it("holds Terry's instance's public values", () => {
    expect(instance).toEqual({
      apiOrigin: "https://api.itinerarywatch.com",
      clerkPublishableKey: "pk_live_Y2xlcmsuaXRpbmVyYXJ5d2F0Y2guY29tJA",
      clerkFrontendApiOrigin: "https://clerk.itinerarywatch.com",
    });
    expect(parseInstance(raw)).toEqual(instance);
  });
});

describe("parseInstance", () => {
  it("accepts a self-hoster's values", () => {
    expect(parseInstance(GOOD)).toEqual(GOOD);
  });

  it.each([null, [], "text", 1])("refuses %j as the whole file", (value: unknown) => {
    expect(() => parseInstance(value)).toThrow(InstanceError);
  });

  it.each([
    ["apiOrigin", { ...GOOD, apiOrigin: undefined }],
    ["clerkPublishableKey", { ...GOOD, clerkPublishableKey: undefined }],
    ["clerkFrontendApiOrigin", { ...GOOD, clerkFrontendApiOrigin: undefined }],
  ])("refuses a file with no %s", (key: string, value: unknown) => {
    expect(() => parseInstance(value)).toThrow(key);
  });

  it("refuses an unknown key, such as a secret put in by mistake", () => {
    expect(() => parseInstance({ ...GOOD, clerkSecretKey: "sk_test_x" })).toThrow("clerkSecretKey");
  });

  it.each([
    "http://api.example.com",
    "https://api.example.com/",
    "https://api.example.com:8443",
    "https://API.example.com",
    "https://localhost",
    "https://api.example.com/path",
    "api.example.com",
    "",
  ])("refuses the API origin %j", (apiOrigin) => {
    expect(() => parseInstance({ ...GOOD, apiOrigin })).toThrow("apiOrigin");
  });

  it("refuses a Frontend API origin that is not an https origin", () => {
    expect(() =>
      parseInstance({ ...GOOD, clerkFrontendApiOrigin: "https://clerk.example.com/" }),
    ).toThrow("clerkFrontendApiOrigin");
  });

  it.each([
    "sk_test_abc",
    "pk_test_",
    "pk_test_!!!",
    `pk_test_${btoa("clerk.example.com")}`,
    `pk_live_${btoa("clerk.other.example$")}`,
    42,
  ])("refuses the publishable key %j", (clerkPublishableKey) => {
    expect(() => parseInstance({ ...GOOD, clerkPublishableKey })).toThrow("clerkPublishableKey");
  });
});
