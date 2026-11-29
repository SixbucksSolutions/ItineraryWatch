/**
 * Celebrity's plain-fetch probe. E0.1-T02-S02 writes it; until then it reports `not_implemented`.
 */

import type { ProbeDeps, ProbeReport } from "./report";
import { NO_RESPONSE } from "./report";

/** Terry's example Celebrity search (README.md, D2). */
export const CELEBRITY_SEARCH_URL =
  "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/** Runs the probe once. It MUST load the search once, with no retries. */
export function probeCelebrity(deps: ProbeDeps): Promise<ProbeReport> {
  return Promise.resolve({
    line: "celebrity",
    method: "plain_fetch",
    searchUrl: CELEBRITY_SEARCH_URL,
    requestUrl: CELEBRITY_SEARCH_URL,
    fetchedAt: deps.now().toISOString(),
    outcome: "failed",
    http: NO_RESPONSE,
    reason: "not_implemented",
    detail: "Celebrity's probe is not written yet, so nothing was fetched.",
    count: null,
    perShip: null,
    results: null,
    market: null,
    subrequests: [],
    notes: [],
  });
}
