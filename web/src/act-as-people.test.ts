import { describe, expect, it } from "vitest";

import { People, PEOPLE_FAILED, type PeopleView, TRY_AGAIN } from "./act-as-people.ts";
import type { AdminUser } from "./admin-api.ts";
import { USERS_ANSWER } from "./admin-fixtures.ts";
import { authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import type { Session } from "./session.ts";
import { type Answer, FakeFetch, fakeApi, USER_ID } from "./testing.ts";

const SERVER_ERROR: Answer = { status: 500, body: { error: "internal_error", message: "No." } };

/**
 * The part over a signed-in admin's session, whose API answers `answers`, what it drew, and the
 * times it showed the one "Not found" page.
 */
function part(
  first: readonly AdminUser[] | null,
  ...answers: readonly Answer[]
): {
  readonly people: People;
  readonly views: PeopleView[];
  readonly fake: FakeFetch;
  readonly lost: () => number;
  readonly clerk: FakeClerk;
} {
  const fake = new FakeFetch(...answers);
  const clerk = new FakeClerk(true);
  const auth = authOf(clerk);
  const session: Session = {
    kind: "signedIn",
    auth,
    api: fakeApi(auth, fake.fetch),
    user: { id: USER_ID, timeZone: null, admin: true },
  };
  const views: PeopleView[] = [];
  let lost = 0;
  const people = new People(
    () => Promise.resolve(session),
    first,
    (view) => {
      views.push(view);
    },
    () => {
      lost += 1;
    },
  );
  return { people, views, fake, lost: () => lost, clerk };
}

describe("the people to act as", () => {
  it("are Admin's first read, when it worked", () => {
    const { people } = part(USERS_ANSWER.users);
    expect(people.view).toStrictEqual({ phase: "ready", people: USERS_ANSWER.users });
  });

  it("are the note that they could not be loaded, in D264's words, when it failed", () => {
    expect(part(null).people.view).toStrictEqual({ phase: "failed", trying: false });
    expect(PEOPLE_FAILED).toBe("The list of people could not be loaded.");
    expect(TRY_AGAIN).toBe("Try again");
  });

  it("are read again, GET /admin/users alone, with Try again", async () => {
    const { people, views, fake } = part(null, { status: 200, body: USERS_ANSWER });
    await people.tryAgain();
    expect(views).toStrictEqual([
      { phase: "failed", trying: true },
      { phase: "ready", people: USERS_ANSWER.users },
    ]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toStrictEqual([
      "GET https://api.example.com/admin/users",
    ]);
  });

  it("keep the note when Try again fails again, and try once at a time", async () => {
    const { people, views, fake } = part(null, SERVER_ERROR);
    const first = people.tryAgain();
    const second = people.tryAgain();
    await Promise.all([first, second]);
    expect(views.at(-1)).toStrictEqual({ phase: "failed", trying: false });
    expect(fake.sent).toHaveLength(1);
  });

  it("show the one Not found page when Try again gets a 404, as the first read's does", async () => {
    const { people, views, lost } = part(null, {
      status: 404,
      body: { error: "not_found", message: "None." },
    });
    await people.tryAgain();
    expect(lost()).toBe(1);
    expect(views).toStrictEqual([{ phase: "failed", trying: true }]);
  });

  it("show the one Not found page when the sign-in ended before Try again, as the first read's does", async () => {
    const { people, clerk, fake, lost } = part(null);
    clerk.tokensLeft = 0;
    await people.tryAgain();
    expect(lost()).toBe(1);
    expect(fake.sent).toStrictEqual([]);
  });

  it("do nothing with Try again once they are read", async () => {
    const { people, fake } = part(USERS_ANSWER.users);
    await people.tryAgain();
    expect(fake.sent).toStrictEqual([]);
  });
});
