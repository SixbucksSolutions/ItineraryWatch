// The look check's fixture for a page that is loading (E0.12-T04-S02, D257, D260). RFC 2119
// keywords; the capitals are load-bearing.
//
// - **In the `loading` state, every `GET` to the API is held, never answered** (`HOLD`), so that
//   each page is drawn as it is while its data is read, and is measured once its loading shapes
//   are shown, after the stylesheet's 250ms. `POST /login` is answered by the world, so the page
//   is signed in. In every other state it answers nothing.
import { type FakeAnswer, type FakeRequest, type Fixture, HOLD } from "./measure-fakes.ts";
import { stateNow } from "./look-states.ts";

function answer(request: Readonly<FakeRequest>): FakeAnswer | undefined {
  return stateNow() === "loading" && request.method === "GET" ? HOLD : undefined;
}

export const fixture: Fixture = answer;
