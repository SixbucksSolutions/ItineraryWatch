// The look check's fixture for an empty home (E0.12-T04-S02, D257). RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **In the `empty` state, `GET /watches` is a user's with no watches**, `{"watches": []}` with
//   the world's facts about the checks, as `look-fixture-acting.ts` answers for Arnold, so that
//   home draws its first-visit page. In every other state it answers nothing.
import { type FakeAnswer, type FakeRequest, type Fixture, json } from "./measure-fakes.ts";
import { CHECKS_FACTS } from "./measure-world.ts";
import { stateNow } from "./look-states.ts";

function answer(
  request: Readonly<FakeRequest>,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  const empty = stateNow() === "empty" && request.method === "GET";
  return empty && request.pathname === "/watches"
    ? json(200, { watches: [], ...CHECKS_FACTS }, headers)
    : undefined;
}

export const fixture: Fixture = answer;
