// The admin routes' answers as the API gives them (`crates/api-lambda/src/admin.rs`), for the
// tests of `/admin` (E0.9-T03-S01). RFC 2119 keywords; the capitals are load-bearing: **every
// value here MUST be made up**: search URLs on the lines' own sites with made-up queries, made-up
// ids, and no title, owner, user id or address, which the routes never answer.

/** A made-up search's id. */
export const FAILING_ID = "search-failing";

/** A second made-up search's id. */
export const READ_ID = "search-read";

/** A third made-up search's id, never checked. */
export const UNCHECKED_ID = "search-unchecked";

/** A made-up Celebrity search's URL. */
export const CELEBRITY_URL = "https://www.celebritycruises.com/cruises?made-up=1";

/** A made-up Norwegian search's URL. */
export const NORWEGIAN_URL = "https://www.ncl.com/vacations?made-up=2";

/** A search whose latest check failed, so it is failing, first as the API orders it. */
export const FAILING_SEARCH = {
  id: FAILING_ID,
  cruiseLine: "celebrity",
  url: CELEBRITY_URL,
  paused: false,
  failing: true,
  failingSince: "2029-03-05",
  lastReadDay: "2029-03-04",
  latestCheck: {
    day: "2029-03-07",
    readAt: "2029-03-07T10:00:05Z",
    outcome: "failed",
    reason: "empty_unconfirmed",
  },
} as const;

/** A search whose latest check was read. */
export const READ_SEARCH = {
  id: READ_ID,
  cruiseLine: "norwegian",
  url: NORWEGIAN_URL,
  paused: false,
  failing: false,
  failingSince: null,
  lastReadDay: "2029-03-07",
  latestCheck: {
    day: "2029-03-07",
    readAt: "2029-03-07T10:02:00Z",
    outcome: "read",
    sailings: 12,
  },
} as const;

/** A search with no check yet. */
export const UNCHECKED_SEARCH = {
  id: UNCHECKED_ID,
  cruiseLine: "norwegian",
  url: NORWEGIAN_URL,
  paused: false,
  failing: false,
  failingSince: null,
  lastReadDay: null,
  latestCheck: null,
} as const;

/** `GET /admin/searches`' answer: failing first, as the API orders them. */
export const SEARCHES = {
  searches: [FAILING_SEARCH, READ_SEARCH, UNCHECKED_SEARCH],
} as const;

/** Celebrity's use today: two checks, one with no time recorded. */
export const CELEBRITY_LINE = {
  cruiseLine: "celebrity",
  paused: false,
  checks: 2,
  requests: 3,
  elapsedMs: null,
  caps: { maxPages: 5, pageSize: 24 },
} as const;

/** Norwegian's use today: one check of 12.3 seconds. */
export const NORWEGIAN_LINE = {
  cruiseLine: "norwegian",
  paused: false,
  checks: 1,
  requests: 25,
  elapsedMs: 12_300,
  caps: { maxRequests: 49, deadlineSeconds: 780 },
} as const;

/** `GET /admin/lines`' answer. */
export const LINES_ANSWER = {
  day: "2029-03-07",
  lines: [CELEBRITY_LINE, NORWEGIAN_LINE],
} as const;

/** `GET /admin/settings`' answer with the defaults: every 7 days, no line paused. */
export const DEFAULT_SETTINGS = { reminderDays: 7, pausedLines: [] } as const;

/** `GET /watches`' answer for the admin's own watches: checks ran on the line's day. */
export const WATCHES_ANSWER = {
  watches: [],
  lastCheckDay: "2029-03-07",
  checksStopped: false,
} as const;

/** `GET /watches`' answer once checks have stopped: the last was on 2029-03-04. */
export const STOPPED_WATCHES_ANSWER = {
  watches: [],
  lastCheckDay: "2029-03-04",
  checksStopped: true,
} as const;

/** A made-up user who is not an admin, whom an admin can act as (E0.12-T03-S05). */
export const ACTED_ID = "5b1d9e2a-7c3f-4a8b-9d6e-0f1a2b3c4d5e";

/** `GET /admin/users`' answer: the users who are not admins, by address (D252). */
export const USERS_ANSWER = {
  users: [
    { id: "8e2a4c6d-1b3f-4e5a-8c7d-9f0e1d2c3b4a", email: "arnold@example.com" },
    { id: ACTED_ID, email: "harold@example.com" },
    {
      id: "c2d3e4f5-a6b7-4c8d-9e0f-1a2b3c4d5e6f",
      email: "margaret.and.theodore.ellsworth-whitcombe.family@example.com",
    },
  ],
} as const;
