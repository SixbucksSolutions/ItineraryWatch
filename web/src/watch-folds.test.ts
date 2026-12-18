import { describe, expect, it } from "vitest";

import { type FoldStorage, Folds, foldsKey, foldsOf } from "./watch-folds.ts";

const WATCH_ID = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";

/** A storage in memory, as `sessionStorage` is for one tab. */
class MemoryStorage implements FoldStorage {
  public readonly items = new Map<string, string>();

  public readonly getItem = (key: string): string | null => this.items.get(key) ?? null;

  public readonly setItem = (key: string, value: string): void => {
    this.items.set(key, value);
  };
}

describe("foldsOf", () => {
  it("reads a JSON list of names", () => {
    expect([...foldsOf('["a","b"]')]).toStrictEqual(["a", "b"]);
  });

  it("ignores a value that does not parse, or is not a list of names", () => {
    for (const stored of [null, "", "{", "[1]", '{"a":1}', '"a"', "null", '["a",2]']) {
      expect([...foldsOf(stored)]).toStrictEqual([]);
    }
  });
});

/** A storage the browser refuses, as it does with storage turned off. */
function refused(): FoldStorage {
  throw new Error("SecurityError");
}

/** No storage at all. */
const nowhere = new Map<string, FoldStorage>();

describe("Folds", () => {
  it("starts with every fold closed, and keeps those left open, keyed by the watch", () => {
    const storage = new MemoryStorage();
    const folds = new Folds(() => storage, WATCH_ID);
    expect(folds.isOpen("celebrity-sailings")).toBe(false);
    folds.toggled("celebrity-sailings", true);
    folds.toggled("norwegian-gone", true);
    folds.toggled("norwegian-gone", false);
    expect(storage.items.get(foldsKey(WATCH_ID))).toBe('["celebrity-sailings"]');
    const again = new Folds(() => storage, WATCH_ID);
    expect(again.isOpen("celebrity-sailings")).toBe(true);
    expect(new Folds(() => storage, "another-watch").isOpen("celebrity-sailings")).toBe(false);
  });

  it("ignores a stored value that does not parse, never an error", () => {
    const storage = new MemoryStorage();
    storage.items.set(foldsKey(WATCH_ID), "not json");
    const folds = new Folds(() => storage, WATCH_ID);
    expect(folds.isOpen("not json")).toBe(false);
    folds.toggled("a", true);
    expect(storage.items.get(foldsKey(WATCH_ID))).toBe('["a"]');
  });

  it("goes on with every fold closed when the storage is refused or missing", () => {
    const folds = new Folds(refused, WATCH_ID);
    expect(folds.isOpen("a")).toBe(false);
    expect(() => {
      folds.toggled("a", true);
    }).not.toThrow();
    expect(folds.isOpen("a")).toBe(true);
    const throwing: FoldStorage = {
      getItem: () => {
        throw new Error("Refused");
      },
      setItem: () => {
        throw new Error("Full");
      },
    };
    const kept = new Folds(() => throwing, WATCH_ID);
    expect(() => {
      kept.toggled("b", true);
    }).not.toThrow();
    expect(new Folds(() => nowhere.get("session"), WATCH_ID).isOpen("b")).toBe(false);
  });
});
