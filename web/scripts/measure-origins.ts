// The API's and Clerk's origins of the live site, read from its own Content Security Policy
// (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are load-bearing.
//
// **No live instance's value is committed** (the epic): the live origin is a command-line argument,
// and the two other origins its page talks to are read from the policy the live site sends,
// `connect-src`, which `src/headers.ts` writes as the API's origin and then Clerk's Frontend API's.
// A `connect-src` of another shape fails the run, since a bytes' split by the wrong origins would
// be a wrong table.

/** The API's and Clerk's origins named by a policy `csp`. */
export function originsFromCsp(csp: string): { readonly api: string; readonly clerk: string } {
  const directive = csp
    .split(";")
    .map((part) => part.trim())
    .find((part) => part.startsWith("connect-src "));
  const sources = directive?.split(/\s+/u).slice(1) ?? [];
  const [api, clerk, ...rest] = sources;
  const origin = /^https:\/\/[a-z0-9.-]+$/u;
  if (
    api === undefined ||
    clerk === undefined ||
    rest.length > 0 ||
    !origin.test(api) ||
    !origin.test(clerk)
  ) {
    throw new Error("The live site's connect-src is not the API's origin and then Clerk's.");
  }
  return { api, clerk };
}

/** Reads the live site's policy with one plain `GET` of its home page, signed out. */
export async function liveOrigins(
  appOrigin: string,
): Promise<{ readonly api: string; readonly clerk: string }> {
  const response = await fetch(appOrigin, { redirect: "manual" });
  const csp = response.headers.get("content-security-policy");
  if (!response.ok || csp === null) {
    throw new Error(`${appOrigin} gave no 200 with a Content-Security-Policy.`);
  }
  return originsFromCsp(csp);
}
