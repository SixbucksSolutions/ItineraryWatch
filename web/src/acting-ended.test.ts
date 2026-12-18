import { describe, expect, it } from "vitest";

import { ACTING_KEY, type Acting, actingStoreOf } from "./acting.ts";
import {
  ENDED_KEY,
  endedOf,
  endedWords,
  type EndedNote,
  followEnded,
  markEnded,
  takeEnded,
} from "./acting-ended.ts";
import type { Session } from "./session.ts";
import { fakeStorage, ignore } from "./testing.ts";

const HAROLD: Acting = { id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f", email: "harold@example.com" };

describe("the note that acting ended", () => {
  it("says it in the architect's words, exactly (D264)", () => {
    expect(endedWords(HAROLD.email)).toBe(
      "You are no longer acting as harold@example.com. ItineraryWatch could not find them as someone you can act as.",
    );
  });

  it("is shown once: taking the flag clears it", () => {
    const storage = fakeStorage();
    markEnded(storage, HAROLD.email);
    expect(storage.items.get(ENDED_KEY)).toBe(JSON.stringify({ email: HAROLD.email }));
    expect(takeEnded(storage)).toBe(HAROLD.email);
    expect(storage.items.has(ENDED_KEY)).toBe(false);
    expect(takeEnded(storage)).toBeNull();
  });

  it.each([
    ["text that is not JSON", "{harold"],
    ["a list", "[]"],
    ["no address", "{}"],
    ["an empty address", JSON.stringify({ email: " " })],
    ["an address that is not text", JSON.stringify({ email: 1 })],
  ])("ignores and clears a flag with %s", (_name: string, text: string) => {
    const storage = fakeStorage();
    storage.setItem(ENDED_KEY, text);
    expect(endedOf(text)).toBeNull();
    expect(takeEnded(storage)).toBeNull();
    expect(storage.items.has(ENDED_KEY)).toBe(false);
  });

  it("holds no note, and never throws, where the browser refuses the storage or gives none", () => {
    const refusing = {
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
    markEnded(refusing, HAROLD.email);
    expect(takeEnded(refusing)).toBeNull();
    markEnded(undefined, HAROLD.email);
    expect(takeEnded()).toBeNull();
  });
});

describe("losing acting", () => {
  it("ends acting and leaves the note for its address, telling the listeners after", () => {
    const storage = fakeStorage();
    const store = actingStoreOf(storage, ignore);
    store.start(HAROLD);
    const heard: (string | null)[] = [];
    store.listen(() => {
      heard.push(store.takeEnded());
    });
    store.lose();
    expect(storage.items.has(ACTING_KEY)).toBe(false);
    expect(heard).toStrictEqual([HAROLD.email]);
    expect(store.takeEnded()).toBeNull();
  });

  it("leaves no note when Stop or signing out ends acting, or when nobody was acted as", () => {
    const store = actingStoreOf(fakeStorage(), ignore);
    store.lose();
    expect(store.takeEnded()).toBeNull();
    store.start(HAROLD);
    store.end();
    expect(store.takeEnded()).toBeNull();
  });
});

describe("followEnded", () => {
  const SIGNED_OUT: Session = { kind: "unavailable", error: "Not here." };

  it("shows a waiting note at the top once the session is known, and each one left later in the bar's place", async () => {
    const store = actingStoreOf(fakeStorage(), ignore);
    store.start(HAROLD);
    store.lose();
    const shown: EndedNote[] = [];
    await followEnded({ session: () => Promise.resolve(SIGNED_OUT), acting: store }, (note) => {
      shown.push(note);
    });
    store.start({ ...HAROLD, email: "arnold@example.com" });
    store.lose();
    store.start(HAROLD);
    store.end();
    expect(shown).toStrictEqual([
      { email: HAROLD.email, place: "top" },
      { email: "arnold@example.com", place: "bar" },
    ]);
  });

  it("never shows a note the session discarded before it was known", async () => {
    const store = actingStoreOf(fakeStorage(), ignore);
    store.start(HAROLD);
    store.lose();
    const shown: EndedNote[] = [];
    const session = (): Promise<Session> => {
      store.takeEnded();
      return Promise.resolve(SIGNED_OUT);
    };
    await followEnded({ session, acting: store }, (note) => {
      shown.push(note);
    });
    expect(shown).toStrictEqual([]);
  });
});
