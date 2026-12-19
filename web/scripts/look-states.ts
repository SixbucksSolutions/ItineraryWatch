// The states a page draws besides its loaded one, which the look check draws on purpose
// (E0.12-T04-S02, D257, D260, D262). RFC 2119 keywords; the capitals are load-bearing.
//
// - **A state's page is a `StateSpec`**, listed in `look-pages.ts`' block for E0.12-T04-S02. The
//   look check names the state the page is drawn in (`enter`) before it loads it, and each state's
//   fixture (`look-fixture-<state>.ts`) answers the API for that state alone (`stateNow`).
// - **A state MUST be seen before its page is measured**: the page is loaded, its button pressed if
//   the state is drawn by one, and `ready`, a CSS selector only that state draws, waited for. **A
//   state that is not drawn is a finding**, never a page measured in some other state.
// - **Clerk's two states are drawn signed out**, by the look check's own answers to the browser
//   (`signedOutWay`), since the measuring tool's fakes answer Clerk for a signed-in admin alone:
//   **Clerk unavailable** refuses the app's own file that holds Clerk's package, so that it cannot
//   load; **the 10-second session fallback** (D262) never answers Clerk's Frontend API, and MUST
//   draw the unavailable page no sooner than 10 seconds after the page loads.
import type { BrowserContext, Page } from "playwright-core";

import type { PageSpec } from "./look.ts";

/** A state the look check draws a page in. */
export type StateName =
  | "loading"
  | "failed"
  | "login-failed"
  | "empty"
  | "form-errors"
  | "clerk-unavailable"
  | "clerk-silent";

/** A page drawn in a state, and how that state is seen to be drawn. */
export interface StateSpec extends PageSpec {
  readonly state: StateName;
  /** A CSS selector that only the state draws: the page is measured once it is there. */
  readonly ready: string;
  /** The id of a button to press once the page is drawn, which draws the state; `null` for none. */
  readonly press: string | null;
  /** The least time, in milliseconds, before the state MAY be drawn: D262's 10 seconds. */
  readonly notBeforeMs: number;
}

/** Whether `page` is drawn in a state. */
export function isState(page: PageSpec): page is StateSpec {
  return "state" in page;
}

let current: StateName | null = null;

/** Name the state `page` is drawn in, or none, before it loads: each fixture reads it. */
export function enter(page: PageSpec): void {
  current = isState(page) ? page.state : null;
}

/** The state the page being drawn is in, or `null` for its loaded one. */
export function stateNow(): StateName | null {
  return current;
}

/** What the look check does with a request of a signed-out page: `app` is the app's origin. */
function signedOutWay(url: string, app: string): "app" | "refuse" | "hold" | "fail" {
  if (url.startsWith(`${app}/`)) {
    const clerkFile = new URL(url).pathname.startsWith("/assets/clerk.");
    return current === "clerk-unavailable" && clerkFile ? "fail" : "app";
  }
  return current === "clerk-silent" ? "hold" : "refuse";
}

/**
 * Answer every request of `context`'s signed-out pages: the app's own from its server, with
 * `extra`, `_headers`' headers; every other origin 503, as when Clerk's Frontend API is down; and,
 * in Clerk's two states, the app's file of Clerk's package failed, or Clerk never answered.
 */
export async function routeSignedOut(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  context: BrowserContext,
  app: string,
  extra: Readonly<Record<string, string>>,
): Promise<void> {
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  await context.route("**/*", async (route) => {
    const way = signedOutWay(route.request().url(), app);
    if (way === "app") {
      const response = await route.fetch();
      await route.fulfill({ response, headers: { ...response.headers(), ...extra } });
    } else if (way === "fail") {
      await route.abort("failed");
    } else if (way === "refuse") {
      await route.fulfill({ status: 503, body: "" });
    }
  });
}

/** The words of `main`, shortened. Runs in the page: self-contained. */
function mainText(): string {
  return (document.querySelector("main")?.textContent ?? "").replaceAll(/\s+/gu, " ").trim();
}

/**
 * Draw `spec`'s state in `page`, which is loading it since `startedAt` (`Date.now()`): press its
 * button, wait for its `ready`, and give its shapes 400ms, past the stylesheet's 250ms. Each
 * finding is returned: a state not drawn, or drawn too soon.
 */
export async function drawState(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  page: Page,
  spec: StateSpec,
  startedAt: number,
): Promise<readonly string[]> {
  try {
    if (spec.press !== null) {
      await page.click(`#${spec.press}`, { timeout: 15_000 });
    }
    await page.waitForSelector(spec.ready, { state: "attached", timeout: 15_000 });
  } catch {
    const text = (await page.evaluate(mainText)).slice(0, 160);
    return [`The ${spec.state} state was not drawn, with no ${spec.ready}: main holds "${text}"`];
  }
  const tookMs = Date.now() - startedAt;
  await page.waitForTimeout(400);
  return tookMs < spec.notBeforeMs
    ? [`The ${spec.state} state was drawn after ${tookMs}ms, before ${spec.notBeforeMs}ms`]
    : [];
}
