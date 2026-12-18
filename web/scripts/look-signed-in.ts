// The look check's signed-in admin (E0.12-T02-S02, D250), through the measuring tool's fakes
// (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are load-bearing.
//
// - **It adds nothing to the measuring tool's world**, only each page's own fixtures
//   (`look-fixtures.ts`, D257): the build is `measure-build.ts`', with a made-up `pk_live_` key; its
//   server is `measure-server.ts`, which gives each response `dist/_headers`' headers; the
//   API's and Clerk's origins are answered by `measure-intercept.ts`, through the Chrome DevTools
//   Protocol's Fetch domain, since Playwright's `page.route` answers a CORS preflight itself.
// - **The fakes are not held back**: the look check times nothing.
// - **The build is made in a folder of its own, removed by its exact path** (D227), never `dist/`.
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import type { CDPSession } from "playwright-core";

import { FIXTURES } from "./look-fixtures.ts";
import { buildLocal } from "./measure-build.ts";
import { intercept, type Problems } from "./measure-intercept.ts";
import type { Origins } from "./measure-network.ts";
import { serveDist } from "./measure-server.ts";
import type { Throttle } from "./measure-throttle.ts";

/** The signed-in build's server, the origins its page talks to, and what no fake answered. */
export interface SignedIn {
  readonly origins: Origins;
  readonly problems: Problems;
  readonly close: () => Promise<void>;
}

const UNTHROTTLED: Throttle = {
  latencyMs: 0,
  throughputKbps: 1_000_000_000,
  cpuSlowdownMultiplier: 1,
};

const WEB_ROOT = join(import.meta.dirname, "..");

/** Build the app for the fakes in a folder of its own, and serve it on the loopback address. */
export async function serveSignedIn(): Promise<SignedIn> {
  const scratch = await mkdtemp(join(tmpdir(), "itinerarywatch-look-"));
  const remove = (): Promise<void> => rm(scratch, { recursive: true, force: true });
  try {
    const example = await readFile(join(WEB_ROOT, "..", "instance.example.json"), "utf8");
    await buildLocal(WEB_ROOT, example, join(scratch, "dist"));
    const served = await serveDist(join(scratch, "dist"));
    return {
      origins: {
        app: served.origin,
        api: "https://api.example.com",
        clerk: "https://clerk.example.com",
      },
      problems: { unanswered: [] },
      close: async () => {
        await served.close();
        await remove();
      },
    };
  } catch (error) {
    await remove();
    throw error;
  }
}

/**
 * Answer the API's and Clerk's requests of `cdp`'s page with the fakes, as a signed-in admin, each
 * page's own fixtures first (`look-fixtures.ts`, D257).
 */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
export async function signIn(cdp: CDPSession, signedIn: SignedIn): Promise<void> {
  await intercept(cdp, signedIn.origins, true, UNTHROTTLED, signedIn.problems, FIXTURES);
}
