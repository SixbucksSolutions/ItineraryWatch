// Gives a `.svelte` import a type for plain `tsc` and for oxlint's type-aware rules. Svelte's own
// declaration of this module is removed from `node_modules` on every run of svelte-check 4.8.1
// (its `removeSvelteAmbientDeclarations`), so that a missing component is an error under
// TypeScript 7; `tsconfig.svelte.json` leaves this file out, so that it stays an error there. It
// is Svelte's declaration without its `type Comp = SvelteComponent` alias, which oxlint's
// `eslint(no-redeclare)` refuses and nothing here uses.
declare module "*.svelte" {
  import type { LegacyComponentType } from "svelte/legacy";
  const component: LegacyComponentType;
  export default component;
}
