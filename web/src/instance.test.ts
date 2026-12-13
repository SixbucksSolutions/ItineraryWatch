import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  appPart,
  DEFAULT_WORKER_NAME,
  INSTANCE_KEYS,
  InstanceError,
  OPTIONAL_INSTANCE_KEYS,
  parseInstance,
  readInstance,
} from "./instance.ts";

// The committed example (D147, 6), which CI builds with: `example.com` values only.
const EXAMPLE_TEXT = readFileSync(new URL("../../instance.example.json", import.meta.url), "utf8");
const EXAMPLE = asRecord(JSON.parse(EXAMPLE_TEXT));

function asRecord(value: unknown): Readonly<Record<string, unknown>> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("instance.example.json is not a JSON object.");
  }
  return Object.fromEntries(Object.entries(value));
}

function changed(changes: Readonly<Record<string, unknown>>): Record<string, unknown> {
  const values: Record<string, unknown> = { ...EXAMPLE, ...changes };
  for (const [key, value] of Object.entries(changes)) {
    if (value === undefined) {
      delete values[key];
    }
  }
  return values;
}

describe("instance.example.json", () => {
  it("gives the app example.com's values", () => {
    expect(readInstance(EXAMPLE_TEXT)).toEqual({
      domain: "example.com",
      apiOrigin: "https://api.example.com",
      clerkPublishableKey: `pk_test_${btoa("clerk.example.com$").replace(/=+$/u, "")}`,
      clerkFrontendApiOrigin: "https://clerk.example.com",
      workerName: "itinerarywatch-web",
    });
  });

  it("holds exactly the required keys the build knows, in their order, and no optional one", () => {
    expect(Object.keys(EXAMPLE)).toEqual([...INSTANCE_KEYS]);
    expect(INSTANCE_KEYS).toHaveLength(17);
    for (const key of OPTIONAL_INSTANCE_KEYS) {
      expect(Object.keys(EXAMPLE)).not.toContain(key);
    }
  });

  it("is accepted with a webWorkerName added, which reaches the Worker's name alone", () => {
    const checked = readInstance(JSON.stringify({ ...EXAMPLE, webWorkerName: "example-web" }));
    expect(checked.workerName).toBe("example-web");
    expect(appPart(checked)).toStrictEqual(appPart(readInstance(EXAMPLE_TEXT)));
  });
});

describe("the Worker's name, webWorkerName (D169)", () => {
  it("is the one optional key", () => {
    expect([...OPTIONAL_INSTANCE_KEYS]).toEqual(["webWorkerName"]);
  });

  it("is itinerarywatch-web when the key is absent", () => {
    expect(DEFAULT_WORKER_NAME).toBe("itinerarywatch-web");
    expect(parseInstance(EXAMPLE).workerName).toBe("itinerarywatch-web");
  });

  it.each(["a", "0", "itinerarywatch-web", "example-web-2", "9lives", "a--b", "a".repeat(63)])(
    "accepts %j",
    (webWorkerName) => {
      expect(parseInstance(changed({ webWorkerName })).workerName).toBe(webWorkerName);
    },
  );

  it.each([
    "Example-web",
    "EXAMPLE",
    "-example",
    "example-",
    "-",
    "a".repeat(64),
    "",
    " ",
    "example web",
    "example_web",
    "example.web",
    "exämple",
    "example-web\n",
    null,
    7,
    true,
    ["example-web"],
  ])("refuses %j, naming the key", (webWorkerName: unknown) => {
    expect(() => parseInstance(changed({ webWorkerName }))).toThrow(
      "ITINERARYWATCH_INSTANCE's webWorkerName is not valid",
    );
  });

  it("leaves the 17 required keys required", () => {
    for (const key of INSTANCE_KEYS) {
      expect(OPTIONAL_INSTANCE_KEYS as readonly string[]).not.toContain(key);
    }
  });
});

describe("readInstance", () => {
  it.each([undefined, "", "  \n"])("refuses %j, naming the variable", (text) => {
    expect(() => readInstance(text)).toThrow(/^ITINERARYWATCH_INSTANCE is not set/u);
  });

  it("refuses a value that is not JSON, naming the variable", () => {
    expect(() => readInstance("{")).toThrow("ITINERARYWATCH_INSTANCE is not JSON.");
  });

  it("reads the JSON it is given", () => {
    const text = JSON.stringify(
      changed({ domain: "example.org", webOrigin: "https://example.org" }),
    );
    expect(readInstance(text).domain).toBe("example.org");
  });
});

describe("parseInstance", () => {
  it.each([null, [], "text", 1])("refuses %j as the whole value", (value: unknown) => {
    expect(() => parseInstance(value)).toThrow("ITINERARYWATCH_INSTANCE is not a JSON object.");
  });

  it.each(["domain", "apiDomainName", "clerkPublishableKey", "clerkFrontendApiOrigin"])(
    "refuses values with no %s, naming it",
    (key) => {
      expect(() => parseInstance(changed({ [key]: undefined }))).toThrow(
        `ITINERARYWATCH_INSTANCE's ${key} is missing.`,
      );
    },
  );

  it("leaves the values the app does not read to the AWS deploy's checks", () => {
    expect(parseInstance(changed({ awsRegion: undefined, clerkPublicKey: 7 })).domain).toBe(
      "example.com",
    );
  });

  it.each(["clerkSecretKey", "webOrign"])("refuses an unknown key, %s, naming it", (key) => {
    expect(() => parseInstance(changed({ [key]: "x" }))).toThrow(key);
  });

  it.each([
    ["domain", "Example.com"],
    ["domain", "localhost"],
    ["domain", "https://example.com"],
    ["domain", 7],
    ["apiDomainName", "api..example.com"],
    ["apiDomainName", "API.example.com"],
    ["apiDomainName", "https://api.example.com"],
    ["apiDomainName", "api.example.com/"],
    ["apiDomainName", "api.example.com:8443"],
    ["apiDomainName", ""],
    ["clerkFrontendApiOrigin", "https://clerk.example.com/"],
    ["clerkFrontendApiOrigin", "http://clerk.example.com"],
  ])("refuses the %s %j, naming it", (key, value) => {
    expect(() => parseInstance(changed({ [key]: value }))).toThrow(
      `ITINERARYWATCH_INSTANCE's ${key} is not valid`,
    );
  });

  it.each([
    "pk_prod_abc",
    "pk_test_",
    "pk_test_!!!",
    `pk_test_${btoa("clerk.example.com")}`,
    `pk_live_${btoa("clerk.other.example$")}`,
    42,
  ])("refuses the publishable key %j", (clerkPublishableKey) => {
    expect(() => parseInstance(changed({ clerkPublishableKey }))).toThrow(
      "ITINERARYWATCH_INSTANCE's clerkPublishableKey is not valid",
    );
  });

  it("refuses an unknown key before reading any value", () => {
    expect(() => parseInstance({ clerkSecretKey: "x" })).toThrow(InstanceError);
  });
});
