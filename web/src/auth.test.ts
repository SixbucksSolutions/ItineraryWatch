import { describe, expect, it } from "vitest";

import { authOf, returnUrl } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { APP_ORIGIN } from "./testing.ts";

describe("authOf", () => {
  it("reports a signed-in user and gives the session's token", async () => {
    const auth = authOf(new FakeClerk(true));
    expect(auth.isSignedIn()).toBe(true);
    expect(await auth.token()).toBe("made-up-token-1");
  });

  it("asks Clerk for a token on every call, keeping none", async () => {
    const clerk = new FakeClerk(true);
    const auth = authOf(clerk);
    expect([await auth.token(), await auth.token()]).toEqual([
      "made-up-token-1",
      "made-up-token-2",
    ]);
    expect(clerk.tokensGiven).toBe(2);
  });

  it("gives no token when no one is signed in", async () => {
    const auth = authOf(new FakeClerk(false));
    expect(auth.isSignedIn()).toBe(false);
    expect(await auth.token()).toBeNull();
  });

  it("follows Clerk's state as it changes", () => {
    const clerk = new FakeClerk(false);
    const auth = authOf(clerk);
    clerk.isSignedIn = true;
    expect(auth.isSignedIn()).toBe(true);
  });

  it("sends the browser to Clerk's sign-in with the URL to come back to", async () => {
    const clerk = new FakeClerk(false);
    await authOf(clerk).signIn(`${APP_ORIGIN}/settings`);
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/settings`]);
  });

  it("signs out through Clerk, to the URL given", async () => {
    const clerk = new FakeClerk(true);
    await authOf(clerk).signOut(`${APP_ORIGIN}/`);
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
  });
});

describe("returnUrl", () => {
  it.each([
    ["/", `${APP_ORIGIN}/`],
    ["/settings", `${APP_ORIGIN}/settings`],
    ["//other.example/x", `${APP_ORIGIN}//other.example/x`],
    ["/a?b#c", `${APP_ORIGIN}/a%3Fb%23c`],
  ])("keeps %j on the app's own origin", (pathname: string, url: string) => {
    expect(returnUrl(APP_ORIGIN, pathname)).toBe(url);
    expect(new URL(returnUrl(APP_ORIGIN, pathname)).origin).toBe(APP_ORIGIN);
  });
});
