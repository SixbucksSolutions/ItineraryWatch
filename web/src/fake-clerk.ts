// A fake Clerk for the unit tests (E0.8-T02-S01): no test loads Clerk's package. RFC 2119 keywords;
// the capitals are load-bearing: **its tokens MUST be made up**, and are new on every call.
import type { ClerkLike } from "./auth.ts";

/** A fake Clerk: a session whose every token is new, and the redirects it was asked for. */
export class FakeClerk implements ClerkLike {
  public isSignedIn: boolean;
  public tokensGiven = 0;
  public readonly signInsTo: string[] = [];
  public readonly signOutsTo: string[] = [];
  public failRedirects = false;
  /** How many tokens it gives before the session ends mid-page, as when it expires elsewhere. */
  public tokensLeft = Number.POSITIVE_INFINITY;
  /** Whether an ended session's `getToken` rejects, rather than giving `null`. */
  public endByRejecting = false;

  public constructor(signedIn: boolean) {
    this.isSignedIn = signedIn;
  }

  public get session(): ClerkLike["session"] {
    if (!this.isSignedIn) {
      return null;
    }
    return {
      getToken: () => {
        if (this.tokensLeft <= 0) {
          return this.endByRejecting
            ? Promise.reject(new Error("The session has ended."))
            : Promise.resolve(null);
        }
        this.tokensLeft -= 1;
        this.tokensGiven += 1;
        return Promise.resolve(`made-up-token-${this.tokensGiven}`);
      },
    };
  }

  public readonly redirectToSignIn = (options: {
    readonly redirectUrl: string;
  }): Promise<unknown> => {
    if (this.failRedirects) {
      return Promise.reject(new Error("Refused."));
    }
    this.signInsTo.push(options.redirectUrl);
    return Promise.resolve(null);
  };

  public readonly signOut = (options: { readonly redirectUrl: string }): Promise<void> => {
    if (this.failRedirects) {
      return Promise.reject(new Error("Refused."));
    }
    this.signOutsTo.push(options.redirectUrl);
    return Promise.resolve();
  };
}
