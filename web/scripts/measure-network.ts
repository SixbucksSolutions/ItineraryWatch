// What `measure.ts` reads from the Chrome DevTools Protocol's Network domain (E0.12-T02-S01, D246).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **Bytes are `encodedDataLength`**, what `Network.loadingFinished` reports for each request:
//   the bytes on the wire, headers included, so a response from the cache is 0 and a revalidation
//   that answers `304` is its headers only.
// - **A request belongs to the page whose document it was made after**: each `Document` request
//   starts a new epoch, and a request made before the next starts is that page's.
// - **The network is quiet** when no request is in flight and none has started or finished for
//   `QUIET_MS`; `measure.ts` then waits `AFTER_QUIET_MS` more before it reads the page.
import type { CDPSession } from "playwright-core";

/** The origins a request's bytes are split by. */
export type Origin = "app" | "api" | "clerk" | "other";

/** The three origins a page talks to, and the split of bytes and requests. */
export interface Origins {
  readonly app: string;
  readonly api: string;
  readonly clerk: string;
}

/** How long the network is still before it is quiet, in milliseconds. */
export const QUIET_MS = 500;

/** How long the page is watched after the network is quiet, in milliseconds. */
export const AFTER_QUIET_MS = 1000;

/** Bytes, or a count, by origin. */
export type ByOrigin = Record<Origin, number>;

/** The origin class of `url`. */
export function originOf(url: string, origins: Readonly<Origins>): Origin {
  let origin: string;
  try {
    origin = new URL(url).origin;
  } catch {
    return "other";
  }
  if (origin === origins.app) {
    return "app";
  }
  if (origin === origins.api) {
    return "api";
  }
  return origin === origins.clerk ? "clerk" : "other";
}

/** An empty `ByOrigin`. */
export function zero(): ByOrigin {
  return { app: 0, api: 0, clerk: 0, other: 0 };
}

interface Seen {
  readonly url: string;
  readonly method: string;
  readonly epoch: number;
  readonly type: string;
  bytes: number;
  fromCache: boolean;
}

/** Follows every request of a page, across its navigations. */
export class Tracker {
  /** The epoch of the document now loaded. */
  public epoch = 0;
  /** When the network last did anything, in `Date.now()` milliseconds. */
  public lastActivity = Date.now();
  readonly #origins: Origins;
  readonly #seen = new Map<string, Seen>();
  readonly #inflight = new Set<string>();

  public constructor(origins: Readonly<Origins>) {
    this.#origins = origins;
  }

  /** Starts following `cdp`'s Network events; the domain MUST be enabled. */
  public attach(cdp: CDPSession): void {
    cdp.on("Network.requestWillBeSent", (event) => {
      this.lastActivity = Date.now();
      if (this.#seen.has(event.requestId) || !/^https?:/u.test(event.request.url)) {
        return;
      }
      if (event.type === "Document") {
        this.epoch += 1;
      }
      this.#seen.set(event.requestId, {
        url: event.request.url,
        method: event.request.method,
        epoch: this.epoch,
        type: event.type ?? "Other",
        bytes: 0,
        fromCache: false,
      });
      this.#inflight.add(event.requestId);
    });
    cdp.on("Network.requestServedFromCache", (event) => {
      const seen = this.#seen.get(event.requestId);
      if (seen !== undefined) {
        seen.fromCache = true;
      }
    });
    cdp.on("Network.loadingFinished", (event) => {
      this.lastActivity = Date.now();
      this.#inflight.delete(event.requestId);
      const seen = this.#seen.get(event.requestId);
      if (seen !== undefined) {
        seen.bytes = event.encodedDataLength;
      }
    });
    cdp.on("Network.loadingFailed", (event) => {
      this.lastActivity = Date.now();
      this.#inflight.delete(event.requestId);
    });
  }

  /** How many requests are in flight. */
  public get inflight(): number {
    return this.#inflight.size;
  }

  /** The requests of `epoch`, as `METHOD url`, bytes and origin, in the order they began. */
  public requestsOf(epoch: number): readonly {
    readonly call: string;
    readonly bytes: number;
    readonly origin: Origin;
    readonly type: string;
    readonly fromCache: boolean;
  }[] {
    return [...this.#seen.values()]
      .filter((seen) => seen.epoch === epoch && /^https?:/u.test(seen.url))
      .map((seen) => ({
        call: `${seen.method} ${new URL(seen.url).pathname}`,
        bytes: seen.bytes,
        origin: originOf(seen.url, this.#origins),
        type: seen.type,
        fromCache: seen.fromCache,
      }));
  }
}

/** The bytes and the requests of `epoch`'s page, by origin. */
export function totals(tracker: Tracker, epoch: number): { bytes: ByOrigin; requests: ByOrigin } {
  const bytes = zero();
  const requests = zero();
  for (const request of tracker.requestsOf(epoch)) {
    bytes[request.origin] += request.bytes;
    requests[request.origin] += 1;
  }
  return { bytes, requests };
}

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => {
    setTimeout(resolve, ms);
  });

/**
 * Wait until the network is quiet, then `AFTER_QUIET_MS` more; throws after `timeoutMs` if it never
 * is, since a page that never settles has no number to give.
 */
export async function settle(tracker: Tracker, timeoutMs = 30_000): Promise<void> {
  const started = Date.now();
  while (tracker.inflight > 0 || Date.now() - tracker.lastActivity < QUIET_MS) {
    if (Date.now() - started > timeoutMs) {
      throw new Error(`The network was not quiet in ${String(timeoutMs)}ms.`);
    }
    await sleep(25);
  }
  await sleep(AFTER_QUIET_MS);
}

export { sleep };
