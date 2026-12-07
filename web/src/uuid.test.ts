// The one check of a sailing's id (E0.8-T06-S01, D140).
import { describe, expect, it } from "vitest";

import { isUuidV4 } from "./uuid.ts";
import { SAILING_ID } from "./testing.ts";

describe("isUuidV4", () => {
  it.each(["8", "9", "a", "b"])("takes a UUIDv4 in lowercase of the variant %s", (variant) => {
    expect(isUuidV4(`0a1b2c3d-4e5f-4a6b-${variant}c7d-8e9f0a1b2c3d`)).toBe(true);
    expect(isUuidV4(SAILING_ID)).toBe(true);
  });

  it.each<[string, unknown]>([
    ["an uppercase id", SAILING_ID.toUpperCase()],
    ["a version 1 id", "7c9e6679-7425-10de-944b-e07fc1f90ae7"],
    ["a version 7 id", "7c9e6679-7425-70de-944b-e07fc1f90ae7"],
    ["a variant of 0", "7c9e6679-7425-40de-044b-e07fc1f90ae7"],
    ["a variant of c", "7c9e6679-7425-40de-c44b-e07fc1f90ae7"],
    ["the nil UUID", "00000000-0000-0000-0000-000000000000"],
    ["no hyphens", "7c9e6679742540de944be07fc1f90ae7"],
    ["braces", `{${SAILING_ID}}`],
    ["a URN", `urn:uuid:${SAILING_ID}`],
    ["a line break after it", `${SAILING_ID}\n`],
    ["an empty text", ""],
    ["null", null],
    ["a number", 7],
  ])("refuses %s", (_why: string, value: unknown) => {
    expect(isUuidV4(value)).toBe(false);
  });
});
