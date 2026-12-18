// The look check's fixture for acting as another user (E0.12-T03-S05, D252, D257). RFC 2119
// keywords; the capitals are load-bearing.
//
// - **`GET /admin/users`** answers `look-acting.ts`' made-up people, `{"users": [{"id", "email"}]}`
//   (`crates/README.md`, `api-lambda`; `src/admin-api.ts`' `adminUsersOf`).
// - **A call with `X-Act-As` naming one of them is answered as that person**, as the API does
//   (D252): `GET /users/{id}` with their user, never an admin; `GET /sailings/{id}?user={id}`
//   with each of the world's sailings; for Arnold, who has no watches, `GET /watches` with none; and every
//   other call by the world. **The admin routes and `POST /login` with the header are the one 404**,
//   as the API answers them, and so is a header naming anyone else.
// - **`LOST`'s people are read at the login, and every later call for them is the one 404**
//   (D264), as when the API stops finding someone between the login and the page's own read.
// - **It answers only the paths and ids it makes up, and the world's ids it reads** (`measure-world.ts`,
//   which it MUST NOT change), with `example.com` addresses alone.
import { ARNOLD, HAROLD, LOST, PEOPLE, type Person } from "./look-acting.ts";
import {
  apiAnswer,
  type FakeAnswer,
  type FakeRequest,
  type Fixture,
  json,
} from "./measure-fakes.ts";
import { CHECKS_FACTS, USER_ID } from "./measure-world.ts";

/** The API's one 404 (D113): `{"error", "message"}` (`crates/README.md`). */
const NOT_FOUND = { error: "not_found", message: "Not found." } as const;

/** Each person's stored zone: Harold's is his own, the others have none. */
function userOf(person: Person): Record<string, unknown> {
  const timeZone = person === HAROLD ? "America/Chicago" : null;
  return { id: person.id, email: person.email, timeZone, admin: false };
}

/** The answer to a call acting as `person`, or `undefined` to leave it to the world. */
function actingAnswer(
  request: Readonly<FakeRequest>,
  person: Person,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  const { method, pathname, query } = request;
  if (pathname.startsWith("/admin/") || (method === "POST" && pathname === "/login")) {
    return json(404, NOT_FOUND, headers);
  }
  if (method !== "GET") {
    return undefined;
  }
  if (pathname === `/users/${person.id}`) {
    return json(200, userOf(person), headers);
  }
  if (pathname.startsWith("/sailings/") && query["user"] === person.id) {
    // Every sailing's history the world holds, as the world's user's (D259): a watch's page reads
    // the history of each of its sailings changed in the last 7 days.
    return apiAnswer({ ...request, query: { ...query, user: USER_ID } });
  }
  if (pathname === "/watches" && person === ARNOLD) {
    return json(200, { watches: [], ...CHECKS_FACTS }, headers);
  }
  return undefined;
}

/** The answer to `request`, with `headers`, or `undefined` to leave it to the world. */
function answer(
  request: Readonly<FakeRequest>,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  const actAs = request.headers["x-act-as"];
  const lost = LOST.find(({ id }) => id === actAs);
  if (lost !== undefined) {
    return request.method === "GET" && request.pathname === `/users/${lost.id}`
      ? json(200, userOf(lost), headers)
      : json(404, NOT_FOUND, headers);
  }
  if (actAs !== undefined) {
    const person = PEOPLE.find(({ id }) => id === actAs);
    return person === undefined
      ? json(404, NOT_FOUND, headers)
      : actingAnswer(request, person, headers);
  }
  if (request.method === "GET" && request.pathname === "/admin/users") {
    // Sorted by address, as the API sorts them (D252).
    return json(200, { users: PEOPLE.map(({ id, email }) => ({ id, email })) }, headers);
  }
  return undefined;
}

export const fixture: Fixture = answer;
