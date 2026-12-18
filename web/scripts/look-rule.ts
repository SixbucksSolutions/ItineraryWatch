// What one rule of the look check is, beyond `look.ts`' own (D257). RFC 2119 keywords; the
// capitals are load-bearing.
//
// T03's stories port the mock's `check.mjs` rules their pages draw, each in a module of its own,
// `scripts/look-rule-<name>.ts`, with its test beside it, `scripts/look-rule-<name>.test.ts`, and
// each registered in `look-rules.ts` by one line. So stories running at once add their own files and
// touch one shared line each.
//
// - **`measure` runs in the page**, through Playwright's `evaluate`, which sends its source alone:
//   **it MUST be self-contained**, using nothing declared outside it, as `look-measure.ts`' are. What
//   it returns MUST survive the trip back as JSON.
// - **`judge` runs in Node**, is pure, and is what the rule's test tests: what `measure` read, on a
//   page at a size, to each finding in words. None means the rule passes.
// - **`plants` are the rule's own faults**, by name, each planted in the page before it is measured
//   and each self-contained too. **A rule MUST have at least one**, since a pass is believed only once
//   each kind has been seen to fail; `--plant <name>` plants one.
import type { PageSpec, Size } from "./look.ts";

/** One rule of the look check: what it measures in the page, and how it judges it. */
export interface LookRule<T> {
  /** The rule's name, in kebab case: its module is `look-rule-<name>.ts`. */
  readonly name: string;
  /** Measures the page. Runs in the page: it MUST be self-contained. */
  readonly measure: () => T;
  /** Each finding in what `measure` read, on `page` at `size`; none means it passes. */
  readonly judge: (measured: T, page: PageSpec, size: Size) => readonly string[];
  /** The rule's faults, by name, each planted in the page. Each MUST be self-contained. */
  readonly plants: Readonly<Record<string, () => void>>;
}

/** Runs a function in the page and gives back what it returned: Playwright's `evaluate`. */
export type InPage = <T>(inPage: () => T) => Promise<T>;

/** A rule as `look-check.ts` runs it, whatever its measurement's type. */
export interface Rule {
  readonly name: string;
  readonly plants: Readonly<Record<string, () => void>>;
  /** Measures the page through `evaluate`, and judges it. */
  readonly check: (evaluate: InPage, page: PageSpec, size: Size) => Promise<readonly string[]>;
}

/** `look` as a `Rule`, its measurement's type closed inside it. */
export function ruleOf<T>(look: LookRule<T>): Rule {
  return {
    name: look.name,
    plants: look.plants,
    check: async (evaluate, page, size) => look.judge(await evaluate(look.measure), page, size),
  };
}
