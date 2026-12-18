// A page left behind by acting's change in its tab (E0.12-T03-S05, D264): the reviewer's two
// scenarios, and the back-forward cache.
import { describe, expect, it } from "vitest";

import {
  ACTING_KEY,
  type Acting,
  actingStoreOf,
  reloadIfRestored,
  type StorageLike,
} from "./acting.ts";
import { ENDED_KEY } from "./acting-ended.ts";
import { authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { FakeFetch, fakeApi, fakeStorage } from "./testing.ts";

const HAROLD: Acting = { id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f", email: "harold@example.com" };
const OK = { status: 200, body: { users: [] } } as const;

/** A moment for a call that would be sent to have been sent. */
async function settled(): Promise<void> {
  await new Promise((resolve) => {
    setTimeout(resolve, 20);
  });
}

/** A page of the tab, drawn for the acting `storage` holds now, and the times it was loaded again. */
function pageOf(storage: StorageLike): {
  readonly reloads: () => number;
  readonly store: ReturnType<typeof actingStoreOf>;
} {
  let reloads = 0;
  const store = actingStoreOf(storage, () => {
    reloads += 1;
  });
  return { reloads: () => reloads, store };
}

describe("a page left behind by acting's change", () => {
  it("back to Harold's half-filled form after Stop: nothing is sent as the admin, and the page reloads", async () => {
    const storage = fakeStorage();
    actingStoreOf(storage).start(HAROLD);
    // The form was drawn for Harold.
    const form = pageOf(storage);
    // A later page of the tab: Stop.
    actingStoreOf(storage).end();
    // Back, and the form is sent.
    const fake = new FakeFetch(OK);
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, form.store);
    const sent = api.createWatch({ title: "Alaska in July", searches: [] });
    await Promise.race([sent, settled()]);
    expect(fake.sent).toStrictEqual([]);
    expect(form.reloads()).toBe(1);
  });

  it("back to /admin with a stale bar: nothing is sent with X-Act-As, no note appears, and the page reloads", async () => {
    const storage = fakeStorage();
    actingStoreOf(storage).start(HAROLD);
    // `/admin` was drawn while acting as Harold, its bar naming him.
    const admin = pageOf(storage);
    // A later page of the tab: Stop, back on the admin's own `/admin`.
    actingStoreOf(storage).end();
    // Back to the page with the stale bar, which calls the API.
    const fake = new FakeFetch(OK);
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, admin.store);
    const sent = api.adminUsers();
    await Promise.race([sent, settled()]);
    expect(fake.sent).toStrictEqual([]);
    expect(admin.store.takeEnded()).toBeNull();
    expect(storage.items.has(ENDED_KEY)).toBe(false);
    expect(admin.reloads()).toBe(1);
  });

  it("reloads a page drawn for nobody when the tab acts as someone since", async () => {
    const storage = fakeStorage();
    const page = pageOf(storage);
    actingStoreOf(storage).start(HAROLD);
    const fake = new FakeFetch(OK);
    void fakeApi(authOf(new FakeClerk(true)), fake.fetch, page.store).adminUsers();
    await settled();
    expect(fake.sent).toStrictEqual([]);
    expect(page.reloads()).toBe(1);
  });

  it("sends as before while the tab's acting is what the page was drawn for", async () => {
    const storage = fakeStorage();
    const page = pageOf(storage);
    page.store.start(HAROLD);
    const fake = new FakeFetch(OK);
    await fakeApi(authOf(new FakeClerk(true)), fake.fetch, page.store).adminUsers();
    expect(fake.sent.map(({ actAs }) => actAs)).toStrictEqual([HAROLD.id]);
    expect(page.reloads()).toBe(0);
    expect(storage.items.get(ACTING_KEY)).toBe(JSON.stringify(HAROLD));
  });
});

describe("reloadIfRestored", () => {
  it("loads a page from the back-forward cache again, and no other", () => {
    let reloads = 0;
    const reload = (): void => {
      reloads += 1;
    };
    reloadIfRestored({ persisted: false }, reload);
    expect(reloads).toBe(0);
    reloadIfRestored({ persisted: true }, reload);
    expect(reloads).toBe(1);
  });
});
