// The fake of ItineraryWatch's API, for the signed-in pages of the local build (E0.12-T02-S01,
// D246), and what every fake shares. RFC 2119 keywords; the capitals are load-bearing.
//
// **Each fake is a pure function from a request to an answer**, so that `measure-fakes.test.ts` can
// run the app's own readers over every answer: a fake the app refuses fails that test.
// `measure-intercept.ts` puts the fakes behind the Chrome DevTools Protocol's Fetch domain, on the
// two origins the instance names, and **a request to either origin that no fake answers MUST fail
// the run loudly**. Clerk's Frontend API is `measure-clerk.ts`'.
//
// **Every answer cites where its shape comes from**, in a comment beside it: Clerk's Frontend API
// reference (<https://clerk.com/docs/reference/frontend-api>, read on 2026-12-17), the code of
// `@clerk/clerk-js` 6.50.1 that reads it, or this repository's own reader and `crates/README.md`'s
// `api-lambda` section. **Every value is made up** (`measure-world.ts`): `example.com` addresses,
// ids that name no one, and a token that is not signed.
import {
  adminLines,
  adminSearches,
  adminSettings,
  CHECKS_FACTS,
  listedSailing,
  SAILING_ID,
  SEARCH_URLS,
  sailingHistory,
  USER_ID,
  user,
  WATCH_ID,
  WATCHES,
  watch,
  watchSailings,
} from "./measure-world.ts";

/** A request, as the fakes read it. */
export interface FakeRequest {
  readonly method: string;
  /** The URL's origin, such as `https://api.example.com`. */
  readonly origin: string;
  readonly pathname: string;
  /** The query's parameters, the first of each. */
  readonly query: Readonly<Record<string, string>>;
  /** The request's headers, by lower-case name. */
  readonly headers: Readonly<Record<string, string>>;
}

/** An answer: its status, its headers and its body's text. */
export interface FakeAnswer {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: string;
}

/** A JSON answer with `status`, `value` as its body and `headers` beside its content type. */
export function json(
  status: number,
  value: unknown,
  headers: Readonly<Record<string, string>>,
): FakeAnswer {
  return {
    status,
    headers: { "content-type": "application/json", ...headers },
    body: JSON.stringify(value),
  };
}

/**
 * The API's CORS headers on an answer to `origin`. **As deployed** (`infra/README.md`, "CORS is API
 * Gateway's own configuration"): the one allowed origin, the methods `GET`, `POST`, `PATCH` and
 * `DELETE`, the headers `Authorization`, `Content-Type` and, since E0.12-T02-S05 (D252),
 * `X-Act-As`, no credentials, and a preflight `max-age` of 86,400 seconds. The deployed API allows the instance's `webOrigin` alone; the
 * fake allows the local server's origin, since that is the page's.
 */
function apiCors(origin: string | undefined, preflight: boolean): Record<string, string> {
  if (origin === undefined) {
    return {};
  }
  return preflight
    ? {
        "access-control-allow-origin": origin,
        "access-control-allow-methods": "GET,POST,PATCH,DELETE",
        "access-control-allow-headers": "Authorization,Content-Type,X-Act-As",
        "access-control-max-age": "86400",
      }
    : { "access-control-allow-origin": origin };
}

const NO_STORE = { "cache-control": "private, no-store" };

/**
 * A page's own fake data for the look check (D257), beside the walk's world, which it MUST NOT
 * change: the world is the baseline's fixture, and T04 measures with it. A fixture answers a
 * signed-in call that is not a preflight, given the headers every such answer carries, or gives
 * `undefined` to leave it to the world. **The measuring tool uses none.**
 */
export type Fixture = (
  request: Readonly<FakeRequest>,
  headers: Readonly<Record<string, string>>,
) => FakeAnswer | undefined;

/**
 * The API, for the routes the signed-in pages of the walk call (`crates/README.md`, `api-lambda`;
 * the readers in `src/api.ts`, `src/watch-api.ts`, `src/sailing-history.ts`, `src/admin-api.ts`).
 * `OPTIONS` on any path is the preflight's `204` with no body, `Cache-Control` alone from the
 * function and the CORS headers from API Gateway (D127, D152). **Every other route needs a
 * `Bearer` token, and the sailing's `?user=` MUST be the fake user's id** (D125); a request that
 * fails either, or no fake answers, is `undefined`, which fails the run. `fixtures` are asked
 * first, in order, for a call the token lets through (`Fixture`).
 */
export function apiAnswer(
  request: Readonly<FakeRequest>,
  fixtures: readonly Fixture[] = [],
): FakeAnswer | undefined {
  const { method, pathname, query } = request;
  const origin = request.headers["origin"];
  if (method === "OPTIONS") {
    return { status: 204, headers: { ...NO_STORE, ...apiCors(origin, true) }, body: "" };
  }
  if (!(request.headers["authorization"] ?? "").startsWith("Bearer ")) {
    return undefined;
  }
  const headers = { ...NO_STORE, ...apiCors(origin, false) };
  for (const fixture of fixtures) {
    const answer = fixture(request, headers);
    if (answer !== undefined) {
      return answer;
    }
  }
  if (method === "POST" && pathname === "/login") {
    // `POST /login`: the user, `{"id", "email", "timeZone", "admin"}` (`crates/README.md`).
    return json(200, user(), headers);
  }
  return method === "GET" ? getAnswer(pathname, query, headers) : undefined;
}

function getAnswer(
  pathname: string,
  query: Readonly<Record<string, string>>,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  if (pathname === "/watches") {
    // `GET /watches`: `{"watches": [{"id", "title", "searches"}], "lastCheckDay",
    // "checksStopped"}` (`crates/README.md`, E0.12-T02-S03, D247); `src/api.ts`' `watchesOf`.
    const watches = WATCHES.map(({ id, title }) => ({ id, title, searches: [] }));
    return json(200, { watches, ...CHECKS_FACTS }, headers);
  }
  if (pathname === `/watches/${WATCH_ID}`) {
    return json(200, watch(), headers);
  }
  // Every watch's sailings, which home reads for each watch at once (E0.12-T03-S01, D259): the
  // world holds one watch's, and gives the same to the others.
  if (pathname === "/sailings" && WATCHES.some(({ id }) => id === query["watch"])) {
    return json(200, watchSailings(), headers);
  }
  const history = pathname.startsWith("/sailings/") ? historyOf(pathname.slice(10)) : undefined;
  if (history !== undefined && query["user"] === USER_ID) {
    // Cached by the browser until the next 12:00 UTC (`private, max-age`), as the route is.
    return json(200, history, { ...headers, "cache-control": "private, max-age=3600" });
  }
  if (pathname === `/users/${USER_ID}`) {
    return json(200, user(), headers);
  }
  return adminAnswer(pathname, headers);
}

/**
 * `GET /sailings/{id}?user=`'s history (`src/sailing-history.ts`' `sailingOf`) for `id`: the walk's
 * sailing's, or, for each other sailing `GET /sailings?watch=` lists, the walk's history given that
 * sailing's id, line, ship, date and search (E0.12-T03-S02), since a watch's page reads the history
 * of each sailing changed in the last 7 days (D259). `measure-world.ts` is not changed for it.
 */
function historyOf(id: string): unknown {
  if (id === SAILING_ID) {
    return sailingHistory();
  }
  const lines = ["celebrity", "norwegian"] as const;
  const found = lines
    .flatMap((line) => Array.from({ length: 12 }, (_, n) => listedSailing(line, n)))
    .find((sailing: Readonly<Record<string, unknown>>) => sailing["id"] === id);
  if (found === undefined) {
    return undefined;
  }
  const line = found["line"] === "norwegian" ? "norwegian" : "celebrity";
  const { ship, date } = found;
  const versions: unknown = JSON.parse(
    JSON.stringify(sailingHistory()["versions"])
      .replaceAll('"cruiseLine":"celebrity"', JSON.stringify({ cruiseLine: line }).slice(1, -1))
      .replaceAll('"ship":"Celebrity Beyond"', JSON.stringify({ ship }).slice(1, -1))
      .replaceAll('"departure":"2027-04-10"', JSON.stringify({ departure: date }).slice(1, -1)),
  );
  return {
    id,
    line,
    ship,
    date,
    versions,
    listings: [
      {
        cruiseLine: line,
        url: SEARCH_URLS[line],
        listed: found["listed"],
        spans: [{ first: found["firstListed"], last: found["lastListed"] }],
      },
    ],
  };
}

function adminAnswer(
  pathname: string,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  switch (pathname) {
    case "/admin/searches":
      return json(200, adminSearches(), headers);
    case "/admin/lines":
      return json(200, adminLines(), headers);
    case "/admin/settings":
      return json(200, adminSettings(), headers);
    case "/admin/users":
      // `GET /admin/users` (E0.12-T03-S05, D252): nobody to act as, so that the world holds no
      // more people than its one admin, and `measure-world.ts` is unchanged.
      return json(200, { users: [] }, headers);
    default:
      return undefined;
  }
}
