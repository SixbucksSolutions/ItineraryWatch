import { describe, expect, it } from "vitest";

import { markSaved, SAVED_WORDS, type SavedStorage, savedKey, takeSaved } from "./watch-saved.ts";

const WATCH_ID = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
const OTHER_ID = "0f8fad5b-d9cb-469f-a165-70867728950e";

/** A storage in memory, as `sessionStorage` is for one tab. */
class MemoryStorage implements SavedStorage {
  public readonly items = new Map<string, string>();

  public readonly getItem = (key: string): string | null => this.items.get(key) ?? null;

  public readonly setItem = (key: string, value: string): void => {
    this.items.set(key, value);
  };

  public readonly removeItem = (key: string): void => {
    this.items.delete(key);
  };
}

/** A storage the browser refuses, as it does with storage turned off. */
function refused(): SavedStorage {
  throw new Error("SecurityError");
}

/** No storage at all. */
const nowhere = new Map<string, SavedStorage>();

describe("the saved note", () => {
  it("is shown once on the watch saved, then cleared", () => {
    const storage = new MemoryStorage();
    markSaved(() => storage, WATCH_ID, "changed");
    expect(takeSaved(() => storage, OTHER_ID)).toBeNull();
    expect(takeSaved(() => storage, WATCH_ID)).toBe("Your changes are saved.");
    expect(takeSaved(() => storage, WATCH_ID)).toBeNull();
    expect(storage.items.size).toBe(0);
  });

  it("has the mock's words for a new watch and for a change", () => {
    const storage = new MemoryStorage();
    markSaved(() => storage, WATCH_ID, "new");
    expect(takeSaved(() => storage, WATCH_ID)).toBe(SAVED_WORDS.new);
    expect(SAVED_WORDS).toStrictEqual({
      new: "Your new watch is saved.",
      changed: "Your changes are saved.",
    });
  });

  it("ignores a flag that is not one of the two kinds, and clears it", () => {
    const storage = new MemoryStorage();
    storage.setItem(savedKey(WATCH_ID), '{"kind":"new"}');
    expect(takeSaved(() => storage, WATCH_ID)).toBeNull();
    expect(storage.items.size).toBe(0);
  });

  it("shows no note, and throws nothing, with a storage refused or missing", () => {
    expect(() => {
      markSaved(refused, WATCH_ID, "new");
    }).not.toThrow();
    expect(takeSaved(refused, WATCH_ID)).toBeNull();
    markSaved(() => nowhere.get("session"), WATCH_ID, "new");
    expect(takeSaved(() => nowhere.get("session"), WATCH_ID)).toBeNull();
  });
});
