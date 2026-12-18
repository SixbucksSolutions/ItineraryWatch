import { describe, expect, it } from "vitest";

import { ACTING_KEY, type Acting, actingOf, actingStoreOf, addressPieces } from "./acting.ts";
import { fakeStorage, ignore } from "./testing.ts";

const HAROLD: Acting = { id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f", email: "harold@example.com" };

/** A storage the browser refuses, as with storage turned off. */
const REFUSING = {
  getItem: (): string | null => {
    throw new Error("Refused.");
  },
  setItem: (): void => {
    throw new Error("Refused.");
  },
  removeItem: (): void => {
    throw new Error("Refused.");
  },
};

describe("actingOf", () => {
  it("reads a stored id and address", () => {
    expect(actingOf(JSON.stringify(HAROLD))).toStrictEqual(HAROLD);
    expect(actingOf(JSON.stringify({ ...HAROLD, extra: 1 }))).toStrictEqual(HAROLD);
  });

  it.each([
    ["nothing", null],
    ["text that is not JSON", "{harold"],
    ["a list", "[]"],
    ["no id", JSON.stringify({ email: HAROLD.email })],
    ["an id in upper case", JSON.stringify({ ...HAROLD, id: HAROLD.id.toUpperCase() })],
    [
      "an id of another version",
      JSON.stringify({ ...HAROLD, id: "6f1c2d3e-4a5b-1c6d-8e7f-9a0b1c2d3e4f" }),
    ],
    ["no address", JSON.stringify({ id: HAROLD.id })],
    ["an empty address", JSON.stringify({ id: HAROLD.id, email: " " })],
    ["an address that is not text", JSON.stringify({ id: HAROLD.id, email: 1 })],
  ])("is nobody for %s", (_name: string, text: string | null) => {
    expect(actingOf(text)).toBeNull();
  });
});

describe("ActingStore", () => {
  it("keeps acting in the tab's storage, under its key, until it ends", () => {
    const storage = fakeStorage();
    const store = actingStoreOf(storage, ignore);
    expect(store.current()).toBeNull();
    store.start(HAROLD);
    expect(storage.items.get(ACTING_KEY)).toBe(JSON.stringify(HAROLD));
    expect(actingStoreOf(storage, ignore).current()).toStrictEqual(HAROLD);
    store.end();
    expect(storage.items.has(ACTING_KEY)).toBe(false);
    expect(store.current()).toBeNull();
  });

  it("ignores and clears a stored value that does not parse, never throwing", () => {
    const storage = fakeStorage();
    storage.setItem(ACTING_KEY, "{not json");
    expect(actingStoreOf(storage, ignore).current()).toBeNull();
    expect(storage.items.has(ACTING_KEY)).toBe(false);
  });

  it("is nobody, and never throws, where the browser refuses the storage or gives none", () => {
    for (const store of [actingStoreOf(REFUSING, ignore), actingStoreOf(undefined, ignore)]) {
      expect(store.current()).toBeNull();
      store.start(HAROLD);
      expect(store.current()).toBeNull();
      store.end();
    }
  });

  it("tells each listener when acting starts and ends, and stops telling one that stopped", () => {
    const store = actingStoreOf(fakeStorage(), ignore);
    const heard: (Acting | null)[] = [];
    const stop = store.listen((acting) => {
      heard.push(acting);
    });
    store.start(HAROLD);
    store.end();
    // Ending when nobody is acted as tells no one.
    store.end();
    stop();
    store.start(HAROLD);
    expect(heard).toStrictEqual([HAROLD, null]);
  });
});

describe("addressPieces", () => {
  it("parts a long address after each dot and hyphen before the @, and before the @", () => {
    const email = "margaret.and.theodore.ellsworth-whitcombe.family@example.org";
    const pieces = addressPieces(email);
    expect(pieces).toStrictEqual([
      "margaret.",
      "and.",
      "theodore.",
      "ellsworth-",
      "whitcombe.",
      "family",
      "@example.org",
    ]);
    expect(pieces.join("")).toBe(email);
  });

  it("keeps a short address in two pieces, and one with no @ whole but for its dots", () => {
    expect(addressPieces("harold@example.com")).toStrictEqual(["harold", "@example.com"]);
    expect(addressPieces("a.b")).toStrictEqual(["a.", "b"]);
    expect(addressPieces("")).toStrictEqual([]);
  });
});
