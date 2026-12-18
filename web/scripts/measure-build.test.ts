import { describe, expect, it } from "vitest";

import { readInstance } from "../src/instance.ts";
import { livePublishableKey, localInstance } from "./measure-build.ts";

const EXAMPLE = JSON.stringify({
  domain: "example.com",
  apiDomainName: "api.example.com",
  webOrigin: "https://example.com",
  clerkIssuer: "https://clerk.example.com",
  clerkPublicKey: "made-up",
  clerkPublishableKey: "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k",
  clerkFrontendApiOrigin: "https://clerk.example.com",
  emailDomain: "example.com",
  emailSender: "summaries@example.com",
  awsRegion: "eu-west-1",
  checkerScheduleTime: "09:30",
  apiCertificateId: "00000000-0000-4000-8000-000000000001",
  cloudflareZoneId: "0123456789abcdef0123456789abcdef",
  githubRepository: "example-owner/itinerarywatch",
  githubOwnerId: "999999990001",
  githubRepositoryId: "999999990002",
  bootstrapQualifier: "example",
});

describe("livePublishableKey", () => {
  it("is pk_live_ and the base64 of the host and a dollar sign", () => {
    expect(livePublishableKey("https://clerk.example.com")).toBe(
      "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k",
    );
  });
});

describe("localInstance", () => {
  it("changes only the publishable key, and the app's own check accepts the result", () => {
    const changed = readInstance(localInstance(EXAMPLE));
    const original = readInstance(EXAMPLE);
    expect(changed.clerkPublishableKey).toBe("pk_live_Y2xlcmsuZXhhbXBsZS5jb20k");
    expect({ ...changed, clerkPublishableKey: "" }).toEqual({
      ...original,
      clerkPublishableKey: "",
    });
  });

  it("refuses values with no Frontend API origin", () => {
    expect(() => localInstance("{}")).toThrow(TypeError);
    expect(() => localInstance("[]")).toThrow(TypeError);
  });
});
