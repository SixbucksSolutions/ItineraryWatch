// The web app's sign-in, behind a small interface over Clerk's official JavaScript package
// (E0.8-T02-S01, D106, D120 4). RFC 2119 keywords; the capitals are load-bearing.
//
// - **Clerk's package is used for the session and its token only.** The app draws no sign-in form
//   of its own and loads none of Clerk's: "Sign in" sends the user to the Account Portal, which
//   returns them to `returnUrl` on the app's own origin.
// - **The package is `@clerk/clerk-js`'s `no-rhc` build**, which holds no code that loads a script
//   from another host (`web/README.md` says why). It is imported only when `loadClerk` runs, so that
//   no test and no module but `main.ts` loads it.
// - **A token is fetched from Clerk for each call, and this module MUST NOT keep, log or show
//   one.** Clerk's own cache inside its package is the only one: a token lives 60 seconds (D106).
import type { Instance } from "./instance.ts";

/** What the app asks of its sign-in. Tests give a fake one. */
export interface Auth {
  /** Whether a user is signed in, as Clerk knows once loaded. */
  readonly isSignedIn: () => boolean;
  /** The session's current token, or `null` when no one is signed in. Never cached here. */
  readonly token: () => Promise<string | null>;
  /** Sends the browser to the Account Portal's sign-in, to come back to `returnUrl`. */
  readonly signIn: (returnUrl: string) => Promise<void>;
  /** Signs the user out, then sends the browser to `returnUrl`. */
  readonly signOut: (returnUrl: string) => Promise<void>;
}

/** The part of Clerk's `Clerk` object this module uses, so that tests can give a fake. */
export interface ClerkLike {
  readonly isSignedIn: boolean;
  readonly session: { readonly getToken: () => Promise<string | null> } | null | undefined;
  readonly redirectToSignIn: (options: { readonly redirectUrl: string }) => Promise<unknown>;
  readonly signOut: (options: { readonly redirectUrl: string }) => Promise<void>;
}

/** Return the app's `Auth` over a loaded Clerk. */
export function authOf(clerk: ClerkLike): Auth {
  return {
    isSignedIn: () => clerk.isSignedIn,
    token: async () => (await clerk.session?.getToken()) ?? null,
    signIn: async (to) => {
      await clerk.redirectToSignIn({ redirectUrl: to });
    },
    signOut: async (to) => {
      await clerk.signOut({ redirectUrl: to });
    },
  };
}

/**
 * Load Clerk for `instance`, with its publishable key, and return the app's `Auth` over it.
 *
 * No option but the key is given: the Frontend API is the one the key names, which `instance.ts`
 * checks against `clerkFrontendApiOrigin`, and the sign-in URL is the instance's own, its Account
 * Portal. No UI is given to `load`, so none is loaded.
 */
export async function loadClerk(instance: Instance): Promise<Auth> {
  const { Clerk } = await import("@clerk/clerk-js/no-rhc");
  const clerk = new Clerk(instance.clerkPublishableKey);
  await clerk.load();
  return authOf(clerk);
}

/**
 * The URL to come back to after signing in or out: `pathname` on the app's own `origin`, with no
 * query or fragment, so that nothing Clerk adds to the address is carried back. **It MUST stay on
 * `origin`**: the path is set as the URL's path, never resolved against it, so a path such as
 * `//other.example/` cannot name another host.
 */
export function returnUrl(origin: string, pathname: string): string {
  const url = new URL(origin);
  url.pathname = pathname;
  return url.href;
}
