import { describe, expect, it } from "vitest";

import { FakeClerk } from "./fake-clerk.ts";
import {
  firstView,
  type NotFoundView,
  startNotFound,
  TO_HOME,
  TO_WATCHES,
  UNKNOWN,
} from "./not-found.ts";
import { FakeFetch, fakeContext, userJson } from "./testing.ts";

async function shown(
  context?: Parameters<typeof startNotFound>[0],
): Promise<readonly NotFoundView[]> {
  const views: NotFoundView[] = [firstView(context)];
  await startNotFound(context, (view) => {
    views.push(view);
  });
  return views;
}

describe("Not found", () => {
  it("draws nothing until the session is known, then offers a signed-out visitor the home page", async () => {
    const context = fakeContext(new FakeClerk(false), new FakeFetch().fetch, "/no-such-page");
    expect(await shown(context)).toEqual([UNKNOWN, { kind: "known", back: TO_HOME }]);
  });

  it("offers a signed-in user their watches", async () => {
    const fake = new FakeFetch({ status: 200, body: userJson(null) });
    const context = fakeContext(new FakeClerk(true), fake.fetch, "/no-such-page");
    expect(await shown(context)).toEqual([UNKNOWN, { kind: "known", back: TO_WATCHES }]);
  });

  it("offers a user whose login failed their watches, since the header shows their links", async () => {
    const context = fakeContext(new FakeClerk(true), new FakeFetch({ status: 500 }).fetch);
    expect((await shown(context)).at(-1)).toEqual({ kind: "known", back: TO_WATCHES });
  });

  it("offers the home page when the sign-in has ended or Clerk could not load", async () => {
    const ended = new FakeClerk(true);
    ended.tokensLeft = 0;
    expect((await shown(fakeContext(ended, new FakeFetch().fetch))).at(-1)).toEqual({
      kind: "known",
      back: TO_HOME,
    });
    expect((await shown(fakeContext("unavailable", new FakeFetch().fetch))).at(-1)).toEqual({
      kind: "known",
      back: TO_HOME,
    });
  });

  it("is drawn at once, offering the home page, by a page that gives it no context", async () => {
    expect(await shown()).toEqual([{ kind: "known", back: TO_HOME }]);
  });
});
