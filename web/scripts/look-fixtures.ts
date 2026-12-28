// The look check's own fake data, beside the measuring tool's world (D257). RFC 2119 keywords; the
// capitals are load-bearing.
//
// **A page that needs data the walk's world does not hold gets a fixture of its own**,
// `scripts/look-fixture-<name>.ts`, which exports `fixture` (`measure-fakes.ts`' `Fixture`), and is
// registered by one line here, `(await import("./look-fixture-<name>.ts")).fixture,`, in the order
// of its name. **`measure-world.ts` is the baseline's fixture and MUST NOT change for the look
// check**, since T04 measures with it; a fixture answers only the paths and ids it makes up, with
// `example.com` addresses and made-up ids alone. `look-rules.test.ts` refuses a fixture module that
// is not registered.
import type { Fixture } from "./measure-fakes.ts";

/** Every registered fixture, asked in turn before the world. */
export const FIXTURES: readonly Fixture[] = [
  // One line each, by name: `(await import("./look-fixture-<name>.ts")).fixture,`.
  (await import("./look-fixture-acting.ts")).fixture,
  (await import("./look-fixture-empty.ts")).fixture,
  (await import("./look-fixture-failed.ts")).fixture,
  (await import("./look-fixture-loading.ts")).fixture,
  (await import("./look-fixture-sailing.ts")).fixture,
];
