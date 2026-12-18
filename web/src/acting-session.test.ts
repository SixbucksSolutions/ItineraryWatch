// Acting as another user across the client, the session, the shell and Admin (E0.12-T03-S05):
// `X-Act-As` on every call but `POST /login`, `?user=`, the 404 that ends acting, and Admin hidden.
import { describe, expect, it } from "vitest";

import { ACTING_KEY, type Acting, type ActingStore, actingStoreOf } from "./acting.ts";
import { Admin, type AdminView, NOT_FOUND } from "./admin.ts";
import {
  DEFAULT_SETTINGS,
  LINES_ANSWER,
  SEARCHES,
  USERS_ANSWER,
  WATCHES_ANSWER,
} from "./admin-fixtures.ts";
import { authOf } from "./auth.ts";
import { actAs, headerOf, signOut, stopActing, SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { type Session, startSession } from "./session.ts";
import {
  API_ORIGIN,
  type Answer,
  FakeFetch,
  type FakeStorage,
  fakeStorage,
  fakeApi,
  fakeContext,
  ignore,
  SAILING_ID,
  type Sent,
  USER_ID,
  userJson,
} from "./testing.ts";
import { type Fetch, WORDS } from "./api.ts";

const HAROLD: Acting = { id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f", email: "harold@example.com" };
const HAROLD_JSON = {
  id: HAROLD.id,
  email: HAROLD.email,
  timeZone: "America/Chicago",
  admin: false,
};
const ADMIN_LOGIN: Answer = { status: 200, body: userJson("Europe/Lisbon", true) };
const NOT_FOUND_ANSWER: Answer = { status: 404, body: { error: "not_found", message: "None." } };
const SERVER_ERROR: Answer = { status: 500, body: { error: "internal_error", message: "No." } };

/** A store acting as Harold, over a storage of its own, and the storage. */
function actingAsHarold(): { readonly store: ActingStore; readonly storage: FakeStorage } {
  const storage = fakeStorage();
  const store = actingStoreOf(storage, ignore);
  store.start(HAROLD);
  return { store, storage };
}

/** Each request as its method, its URL and its `X-Act-As`, or `-` for none. */
function lines(sent: readonly Sent[]): string[] {
  return sent.map(
    ({ method, url, actAs: header }) => `${method} ${url.replace(API_ORIGIN, "")} ${header ?? "-"}`,
  );
}

/** A `fetch` that answers nothing until told: what was sent, and a way to answer each. */
interface Deferred {
  readonly fetch: Fetch;
  readonly urls: string[];
  readonly answered: number;
  readonly sentCount: (count: number) => Promise<void>;
  readonly answer: (index: number, status: number, body: unknown) => void;
}

/** Waits `turns` turns of the event loop, or until `done`. */
async function turnsUntil(done: () => boolean, turns: number): Promise<void> {
  if (turns === 0 || done()) {
    return;
  }
  await new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
  await turnsUntil(done, turns - 1);
}

function deferredFetch(): Deferred {
  const urls: string[] = [];
  const answers: ((status: number, text: string) => void)[] = [];
  let answered = 0;
  return {
    fetch: (url) => {
      urls.push(url);
      return new Promise((resolve) => {
        answers.push((status, text) => {
          resolve(new Response(text, { status }));
        });
      });
    },
    urls,
    get answered() {
      return answered;
    },
    // Each request waits on its token first: the client is given a few turns to send them all.
    sentCount: (count) => turnsUntil(() => urls.length >= count, 20),
    answer: (index, status, body) => {
      answered += 1;
      answers[index]?.(status, JSON.stringify(body));
    },
  };
}

/** The session for a signed-in user, `acting` as the store says, the API answering `answers`. */
function sessionWith(
  store: ActingStore,
  ...answers: readonly Answer[]
): { readonly session: Promise<Session>; readonly fake: FakeFetch } {
  const fake = new FakeFetch(...answers);
  const auth = authOf(new FakeClerk(true));
  const session = startSession(
    () => Promise.resolve(auth),
    (given) => fakeApi(given, fake.fetch, store),
    store,
  );
  return { session, fake };
}

describe("the API's client while acting", () => {
  it("sends X-Act-As on every call but POST /login, which never carries it", async () => {
    const { store } = actingAsHarold();
    const fake = new FakeFetch(
      ADMIN_LOGIN,
      { status: 200, body: HAROLD_JSON },
      { status: 200, body: { ...WATCHES_ANSWER } },
      { status: 200, body: HAROLD_JSON },
    );
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, store);
    await api.login();
    await api.user(HAROLD.id);
    await api.watches();
    await api.setTimeZone(HAROLD.id, null);
    expect(lines(fake.sent)).toStrictEqual([
      "POST /login -",
      `GET /users/${HAROLD.id} ${HAROLD.id}`,
      `GET /watches ${HAROLD.id}`,
      `PATCH /users/${HAROLD.id} ${HAROLD.id}`,
    ]);
  });

  it("names the acted user in GET /sailings/{id}'s ?user=, beside X-Act-As", async () => {
    const { store } = actingAsHarold();
    const fake = new FakeFetch(NOT_FOUND_ANSWER);
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, store);
    await api.sailing(SAILING_ID, USER_ID);
    expect(lines(fake.sent)).toStrictEqual([
      `GET /sailings/${SAILING_ID}?user=${HAROLD.id} ${HAROLD.id}`,
    ]);
  });

  it("sends no X-Act-As, and the caller's own ?user=, when not acting", async () => {
    const store = actingStoreOf(fakeStorage(), ignore);
    const fake = new FakeFetch(ADMIN_LOGIN, SERVER_ERROR);
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, store);
    await api.login();
    await api.sailing(SAILING_ID, USER_ID);
    expect(lines(fake.sent)).toStrictEqual([
      "POST /login -",
      `GET /sailings/${SAILING_ID}?user=${USER_ID} -`,
    ]);
  });

  it("ends acting on a 404 to a call that carried the header, and on nothing else", async () => {
    const { store, storage } = actingAsHarold();
    const fake = new FakeFetch(SERVER_ERROR, NOT_FOUND_ANSWER);
    const api = fakeApi(authOf(new FakeClerk(true)), fake.fetch, store);
    expect(await api.watches()).toEqual(expect.objectContaining({ ok: false, notFound: false }));
    expect(store.current()).toStrictEqual(HAROLD);
    expect(await api.watch("7d3f2a1b-4c5e-4f6a-8b7c-9d0e1f2a3b4c")).toEqual(
      expect.objectContaining({ ok: false, notFound: true }),
    );
    expect(store.current()).toBeNull();
    expect(storage.items.has(ACTING_KEY)).toBe(false);
    // The next page drawn says so, once (D264).
    expect(store.takeEnded()).toBe(HAROLD.email);
  });

  it("leaves acting alone on a 404 to POST /login, which carried no header", async () => {
    const { store } = actingAsHarold();
    const fake = new FakeFetch(NOT_FOUND_ANSWER);
    await fakeApi(authOf(new FakeClerk(true)), fake.fetch, store).login();
    expect(store.current()).toStrictEqual(HAROLD);
  });
});

describe("the session while acting", () => {
  it("sends the acted user's read before the login is answered: no round trip is added", async () => {
    const { store } = actingAsHarold();
    const deferred = deferredFetch();
    const auth = authOf(new FakeClerk(true));
    const session = startSession(
      () => Promise.resolve(auth),
      (given) => fakeApi(given, deferred.fetch, store),
      store,
    );
    await deferred.sentCount(2);
    expect(deferred.urls).toStrictEqual([
      `${API_ORIGIN}/login`,
      `${API_ORIGIN}/users/${HAROLD.id}`,
    ]);
    expect(deferred.answered).toBe(0);
    deferred.answer(0, 200, userJson("Europe/Lisbon", true));
    deferred.answer(1, 200, HAROLD_JSON);
    expect(await session).toEqual(expect.objectContaining({ kind: "signedIn", acting: HAROLD }));
  });

  it("is the acted user, never an admin", async () => {
    const { store } = actingAsHarold();
    const { session, fake } = sessionWith(store, ADMIN_LOGIN, { status: 200, body: HAROLD_JSON });
    expect(await session).toEqual(
      expect.objectContaining({
        kind: "signedIn",
        user: { id: HAROLD.id, timeZone: "America/Chicago", admin: false },
        acting: HAROLD,
      }),
    );
    expect(lines(fake.sent)).toStrictEqual([
      "POST /login -",
      `GET /users/${HAROLD.id} ${HAROLD.id}`,
    ]);
  });

  it("has no Admin in the header while acting", async () => {
    const { store } = actingAsHarold();
    const { session } = sessionWith(store, ADMIN_LOGIN, { status: 200, body: HAROLD_JSON });
    expect(headerOf(await session, "/").links.map(({ text }) => text)).toStrictEqual([
      "Your watches",
      "Settings",
    ]);
  });

  it("leaves a caller who is no admin no note and no stored address, after the acted 404", async () => {
    const { store, storage } = actingAsHarold();
    const { session } = sessionWith(store, { status: 200, body: userJson(null) }, NOT_FOUND_ANSWER);
    expect(await session).toEqual(expect.objectContaining({ kind: "signedIn" }));
    expect(store.takeEnded()).toBeNull();
    expect([...storage.items.keys()]).toStrictEqual([]);
  });

  it("ends acting for a login that is not an admin's, as the caller's own", async () => {
    const { store } = actingAsHarold();
    const { session } = sessionWith(store, { status: 200, body: userJson(null) }, NOT_FOUND_ANSWER);
    const known = await session;
    expect(known).toEqual(
      expect.objectContaining({
        kind: "signedIn",
        user: { id: USER_ID, timeZone: null, admin: false },
      }),
    );
    expect(known).not.toHaveProperty("acting");
    expect(store.current()).toBeNull();
  });

  it("ends acting when the acted user's read is the one 404, as the admin's own", async () => {
    const { store } = actingAsHarold();
    const { session } = sessionWith(store, ADMIN_LOGIN, NOT_FOUND_ANSWER);
    expect(await session).toEqual(
      expect.objectContaining({
        kind: "signedIn",
        user: { id: USER_ID, timeZone: "Europe/Lisbon", admin: true },
      }),
    );
    expect(store.current()).toBeNull();
    expect(store.takeEnded()).toBe(HAROLD.email);
  });

  it("ends acting for an admin with no user item of their own yet, D252's one 404 (D264)", async () => {
    // `POST /login` makes the admin's item, but the acted read sent at once with it is refused
    // with the one 404, as the API refuses `X-Act-As` from a caller with no item of their own.
    const { store } = actingAsHarold();
    const { session, fake } = sessionWith(
      store,
      { status: 200, body: userJson(null, true) },
      NOT_FOUND_ANSWER,
    );
    expect(await session).toEqual(
      expect.objectContaining({
        kind: "signedIn",
        user: { id: USER_ID, timeZone: null, admin: true },
      }),
    );
    expect(await session).not.toHaveProperty("acting");
    expect(store.current()).toBeNull();
    expect(store.takeEnded()).toBe(HAROLD.email);
    expect(lines(fake.sent)).toStrictEqual([
      "POST /login -",
      `GET /users/${HAROLD.id} ${HAROLD.id}`,
    ]);
  });

  it("keeps acting, and fails in words, when the acted user cannot be read otherwise", async () => {
    const { store } = actingAsHarold();
    const { session } = sessionWith(store, ADMIN_LOGIN, SERVER_ERROR);
    expect(await session).toEqual(
      expect.objectContaining({ kind: "failed", error: WORDS.server, signIn: false }),
    );
    expect(store.current()).toStrictEqual(HAROLD);
  });

  it("fails as the login does when the login fails", async () => {
    const { store } = actingAsHarold();
    const { session } = sessionWith(store, SERVER_ERROR, { status: 200, body: HAROLD_JSON });
    expect(await session).toEqual(expect.objectContaining({ kind: "failed", error: WORDS.server }));
  });

  it("ends acting on a signed-out visit, calling nothing", async () => {
    const { store } = actingAsHarold();
    const fake = new FakeFetch();
    const auth = authOf(new FakeClerk(false));
    const session = await startSession(
      () => Promise.resolve(auth),
      (given) => fakeApi(given, fake.fetch, store),
      store,
    );
    expect(session.kind).toBe("signedOut");
    expect(store.current()).toBeNull();
    expect(fake.sent).toStrictEqual([]);
  });
});

describe("starting and ending acting", () => {
  it("acts as the person chosen, opening their home", () => {
    const paths: string[] = [];
    const context = fakeContext(
      new FakeClerk(true),
      new FakeFetch().fetch,
      "/admin",
      null,
      (path) => {
        paths.push(path);
      },
    );
    actAs(context, HAROLD);
    expect(context.acting.current()).toStrictEqual(HAROLD);
    expect(paths).toStrictEqual(["/"]);
  });

  it("stops with Stop, going back to /admin", () => {
    const paths: string[] = [];
    const { store } = actingAsHarold();
    const context = fakeContext(
      new FakeClerk(true),
      new FakeFetch().fetch,
      "/settings",
      null,
      (path) => {
        paths.push(path);
      },
      store,
    );
    stopActing(context);
    expect(store.current()).toBeNull();
    expect(paths).toStrictEqual(["/admin"]);
  });

  it("ends acting when the admin signs out", async () => {
    const { store } = actingAsHarold();
    const clerk = new FakeClerk(true);
    const fake = new FakeFetch(ADMIN_LOGIN, { status: 200, body: HAROLD_JSON });
    const context = fakeContext(clerk, fake.fetch, "/settings", null, undefined, store);
    expect(await signOut(context)).toBeNull();
    expect(store.current()).toBeNull();
    expect(clerk.signOutsTo).toStrictEqual(["https://app.example.com/"]);
  });

  it("keeps acting, the bar and the failed sign-out's note, when signing out fails", async () => {
    const { store } = actingAsHarold();
    const clerk = new FakeClerk(true);
    clerk.failRedirects = true;
    const fake = new FakeFetch(ADMIN_LOGIN, { status: 200, body: HAROLD_JSON });
    const context = fakeContext(clerk, fake.fetch, "/settings", null, undefined, store);
    expect(await signOut(context)).toBe(SWITCH_FAILED);
    expect(store.current()).toStrictEqual(HAROLD);
  });
});

const READS: readonly Answer[] = [
  { status: 200, body: SEARCHES },
  { status: 200, body: LINES_ANSWER },
  { status: 200, body: DEFAULT_SETTINGS },
  { status: 200, body: WATCHES_ANSWER },
];

async function admin(
  store: ActingStore,
  ...answers: readonly Answer[]
): Promise<{ readonly views: AdminView[]; readonly fake: FakeFetch }> {
  const fake = new FakeFetch(...answers);
  const views: AdminView[] = [];
  const context = fakeContext(new FakeClerk(true), fake.fetch, "/admin", null, undefined, store);
  await new Admin(context, (view) => {
    views.push(view);
  }).start();
  return { views, fake };
}

describe("Admin and acting", () => {
  it("reads the people to act as at once with its other reads", async () => {
    const { views, fake } = await admin(
      actingStoreOf(fakeStorage(), ignore),
      ADMIN_LOGIN,
      ...READS,
      {
        status: 200,
        body: USERS_ANSWER,
      },
    );
    expect(views.at(-1)?.phase).toBe("ready");
    expect(views.at(-1)?.people).toStrictEqual(USERS_ANSWER.users);
    expect(lines(fake.sent).at(-1)).toBe("GET /admin/users -");
  });

  it("leaves the part out, and still draws, when the people cannot be read", async () => {
    const { views } = await admin(
      actingStoreOf(fakeStorage(), ignore),
      ADMIN_LOGIN,
      ...READS,
      SERVER_ERROR,
    );
    expect(views.at(-1)).toEqual(expect.objectContaining({ phase: "ready", people: null }));
  });

  it("is the one Not found page when the people's read is the one 404", async () => {
    const { views } = await admin(
      actingStoreOf(fakeStorage(), ignore),
      ADMIN_LOGIN,
      ...READS,
      NOT_FOUND_ANSWER,
    );
    expect(views).toStrictEqual([NOT_FOUND]);
  });

  it("is the one Not found page while acting, calling no admin route", async () => {
    const { store } = actingAsHarold();
    const { views, fake } = await admin(store, ADMIN_LOGIN, { status: 200, body: HAROLD_JSON });
    expect(views).toStrictEqual([NOT_FOUND]);
    expect(lines(fake.sent)).toStrictEqual([
      "POST /login -",
      `GET /users/${HAROLD.id} ${HAROLD.id}`,
    ]);
  });
});
