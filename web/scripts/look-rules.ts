// The look check's registered rules (D257), beyond `look.ts`' own. RFC 2119 keywords; the capitals
// are load-bearing.
//
// **Each rule is registered by one line here**, `(await import("./look-rule-<name>.ts")).rule,`, in
// the order of its name, and its module exports `rule`, made by `ruleOf` (`look-rule.ts`).
// `look-rules.test.ts` refuses a `look-rule-*.ts` module that is not registered, two rules of one
// name, and a fault's name that another rule or `look-plant.ts` already holds.
import type { PageSpec, Size } from "./look.ts";
import type { InPage, Rule } from "./look-rule.ts";

/** Every registered rule, by name. */
export const RULES: readonly Rule[] = [
  // One line each, in the order of their names: `(await import("./look-rule-<name>.ts")).rule,`.
  (await import("./look-rule-acting-bar.ts")).rule,
  (await import("./look-rule-button-edge.ts")).rule,
  (await import("./look-rule-column-edges.ts")).rule,
  (await import("./look-rule-date-whole.ts")).rule,
  (await import("./look-rule-day-heading.ts")).rule,
  (await import("./look-rule-fill-padding.ts")).rule,
  (await import("./look-rule-fill-reach.ts")).rule,
  (await import("./look-rule-first-now.ts")).rule,
  (await import("./look-rule-nothing-changed.ts")).rule,
  (await import("./look-rule-select-text.ts")).rule,
  (await import("./look-rule-type-scale.ts")).rule,
];

/** Each registered rule's faults, by name: `look-check.ts`' `--plant` takes these too. */
export const RULE_PLANTS: ReadonlyMap<string, () => void> = new Map(
  RULES.flatMap((rule) => Object.entries(rule.plants)),
);

/** Every registered rule's findings on `page` at `size`, measured through `evaluate`, in order. */
export async function checkRules(
  evaluate: InPage,
  page: PageSpec,
  size: Size,
): Promise<readonly string[]> {
  const found = await Promise.all(RULES.map((rule) => rule.check(evaluate, page, size)));
  return found.flat();
}
