// Puts the fakes, or a guard, behind the Chrome DevTools Protocol's Fetch domain
// (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are load-bearing.
//
// - **Locally, the API's origin and Clerk's are faked**: each request is answered by
//   `measure-fakes.ts` or `measure-clerk.ts`, **held back by the throttle's latency and the time
//   its bytes take**. Chrome's network emulation does not reach a request the Fetch domain
//   fulfils, which this story's probe measured: a 2 MiB answer took 36ms with the emulation on,
//   against 1,953ms from the local server.
// - **A preflight is held back too.** Playwright's `page.route` answers a CORS preflight itself,
//   with no hold-back and without reaching the route's handler, so this module uses the Fetch
//   domain directly: a preflight reaches it, and is answered as the API answers it.
// - **A request that no fake answers fails the run**: it is refused with `BlockedByClient` and
//   written to `Problems.unanswered`. **A request a fixture answers with `HOLD` is never
//   answered**, and stays paused until its page goes.
// - **Live, nothing is faked**: the guard continues a `GET` to Clerk's origin, which an anonymous
//   visitor's page makes, and refuses anything else to Clerk's origin and every request to the
//   API's, which a signed-out page never makes.
import type { CDPSession } from "playwright-core";

import { clerkAnswer } from "./measure-clerk.ts";
import {
  apiAnswer,
  type FakeAnswer,
  type FakeRequest,
  type Fixture,
  HOLD,
} from "./measure-fakes.ts";
import type { Origins } from "./measure-network.ts";
import { sleep } from "./measure-network.ts";
import { holdBack, type Throttle } from "./measure-throttle.ts";

/** Requests to the API's or Clerk's origin no fake answers, or that the live guard refused. */
export interface Problems {
  readonly unanswered: string[];
}

/** The fake's request for a paused `request`. */
export function fakeRequestOf(request: {
  readonly method: string;
  readonly url: string;
  readonly headers: Readonly<Record<string, string>>;
}): FakeRequest {
  const url = new URL(request.url);
  return {
    method: request.method,
    origin: url.origin,
    pathname: url.pathname,
    query: Object.fromEntries(url.searchParams),
    headers: Object.fromEntries(
      Object.entries(request.headers).map(([name, value]) => [name.toLowerCase(), value]),
    ),
  };
}

/** The fake's answer to `request`, or `undefined` when none answers it; `fixtures` are the look check's. */
export function answerOf(
  request: Readonly<FakeRequest>,
  origins: Readonly<Origins>,
  nowSeconds: number,
  fixtures: readonly Fixture[] = [],
): FakeAnswer | undefined {
  if (request.origin === origins.api) {
    return apiAnswer(request, fixtures);
  }
  return request.origin === origins.clerk
    ? clerkAnswer(request, nowSeconds, origins.app)
    : undefined;
}

function ignore(promise: Promise<unknown>): void {
  promise.catch(() => {
    // A page closed while a request was held back is no failure: the answer is dropped.
  });
}

/**
 * Starts answering, or guarding, the API's and Clerk's requests of `cdp`'s page. `faked` is
 * whether the origins are faked: if not, they are guarded. `fixtures` are the look check's alone
 * (`Fixture`); the measuring tool gives none.
 */
export async function intercept(
  cdp: CDPSession,
  origins: Readonly<Origins>,
  faked: boolean,
  throttle: Readonly<Throttle>,
  problems: Problems,
  fixtures: readonly Fixture[] = [],
): Promise<void> {
  await cdp.send("Fetch.enable", {
    patterns: [{ urlPattern: `${origins.api}/*` }, { urlPattern: `${origins.clerk}/*` }],
  });
  cdp.on("Fetch.requestPaused", (event) => {
    const { requestId } = event;
    const request = fakeRequestOf(event.request);
    const refuse = (): void => {
      problems.unanswered.push(`${request.method} ${request.origin}${request.pathname}`);
      ignore(cdp.send("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" }));
    };
    if (!faked) {
      if (request.origin === origins.clerk && request.method === "GET") {
        ignore(cdp.send("Fetch.continueRequest", { requestId }));
      } else {
        refuse();
      }
      return;
    }
    const answer = answerOf(request, origins, Math.floor(Date.now() / 1000), fixtures);
    if (answer === undefined) {
      refuse();
      return;
    }
    if (answer === HOLD) {
      return;
    }
    const body = Buffer.from(answer.body);
    ignore(
      sleep(holdBack(throttle, body.length)).then(() =>
        cdp.send("Fetch.fulfillRequest", {
          requestId,
          responseCode: answer.status,
          responseHeaders: Object.entries(answer.headers).map(([name, value]) => ({ name, value })),
          body: body.toString("base64"),
        }),
      ),
    );
  });
}
