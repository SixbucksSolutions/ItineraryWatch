/**
 * Norwegian's plain-fetch probe. E0.1-T02-S03 writes it; until then it reports `not_implemented`.
 */

import type { ProbeDeps, ProbeReport } from "./report";
import { NO_RESPONSE } from "./report";

/** The Norwegian search for the same trip as Terry's Celebrity example (docs/research/norwegian-search.md). */
export const NORWEGIAN_SEARCH_URL =
  "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/** Runs the probe once. It MUST load the search once, and MAY make up to 3 sailings requests (D23). */
export function probeNorwegian(deps: ProbeDeps): Promise<ProbeReport> {
  return Promise.resolve({
    line: "norwegian",
    method: "plain_fetch",
    searchUrl: NORWEGIAN_SEARCH_URL,
    requestUrl: NORWEGIAN_SEARCH_URL,
    fetchedAt: deps.now().toISOString(),
    outcome: "failed",
    http: NO_RESPONSE,
    reason: "not_implemented",
    detail: "Norwegian's probe is not written yet, so nothing was fetched.",
    count: null,
    perShip: null,
    results: null,
    market: null,
    subrequests: [],
    notes: [],
  });
}
