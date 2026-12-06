import { describe, expect, it } from "vitest";

import { redact } from "./redact.ts";

const ID = "0123456789abcdef0123456789abcdef";

describe("redact", () => {
  it.each([
    ["user@example.com's Account", "[address]'s Account"],
    ["Account Name: first.last+tag@mail.example.com", "Account Name: [address]"],
    ["<user@example.com>", "<[address]>"],
    [
      `/accounts/${ID}/workers/scripts/itinerarywatch-web`,
      "/accounts/[id]/workers/scripts/itinerarywatch-web",
    ],
    [
      `Could not route to /client/v4/accounts/${ID.toUpperCase()}/workers`,
      "Could not route to /client/v4/accounts/[id]/workers",
    ],
    [`user ${ID} and ${ID}`, "user [id] and [id]"],
  ])("redacts %j", (line, redacted) => {
    expect(redact(line)).toBe(redacted);
  });

  it.each([
    "Uploaded itinerarywatch-web (1.23 sec)",
    "  itinerarywatch.com (custom domain)",
    "Current Version ID: 00000000-0000-4000-8000-000000000000",
    "Authentication error [code: 10000]",
    `A 31-character run ${ID.slice(1)} and a 33-character one ${ID}0 are not ids`,
    "assets/index-CnhVtZNy.js",
  ])("leaves %j as it is", (line) => {
    expect(redact(line)).toBe(line);
  });
});
