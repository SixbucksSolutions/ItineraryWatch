<script lang="ts">
  // "Act as someone else" on `/admin` (E0.12-T03-S05; D212, D214, D264, the mock): its heading, and
  // the field, the words for nobody yet, or the note that the list could not be loaded. Markup and
  // wiring only (D120 11): the people are act-as-people.ts', the field ActAsField.svelte's.
  import { untrack } from "svelte";

  import { People, PEOPLE_FAILED, type PeopleView, TRY_AGAIN } from "./act-as-people.ts";
  import { ACT_HEADING, NOBODY_YET } from "./act-as-words.ts";
  import ActAsField from "./ActAsField.svelte";
  import type { AdminUser } from "./admin-api.ts";
  import type { Context } from "./context.ts";
  import Icon from "./Icon.svelte";

  // The people Admin read, `null` when they could not be, the context, read once, and what shows
  // the one "Not found" page.
  const props: { people: readonly AdminUser[] | null; context: Context; lost: () => void } =
    $props();
  const context = untrack(() => props.context);
  const people = new People(
    context.session,
    untrack(() => props.people),
    (next) => {
      view = next;
    },
    untrack(() => props.lost),
  );
  let view: PeopleView = $state(people.view);
</script>

<section class="part">
  <h2>{ACT_HEADING}</h2>
  <div class="stack">
    {#if view.phase === "failed"}
      <div class="note calm">
        <Icon name="bad" />
        <div>
          <p>{PEOPLE_FAILED}</p>
          <button class="button" type="button" onclick={people.tryAgain}>{TRY_AGAIN}</button>
        </div>
      </div>
    {:else if view.people.length === 0}
      <p>{NOBODY_YET}</p>
    {:else}
      <ActAsField people={view.people} {context} />
    {/if}
  </div>
</section>
