<script lang="ts">
  // "Act as someone else" on `/admin` (E0.12-T03-S05; D212, D214, the mock): the ARIA editable
  // combobox with a list, and "Act as this person". Markup and wiring only (D120 11): its state is
  // act-as.ts's, its words act-as-words.ts', where the list goes acting-dom.ts', and switching
  // context.ts'.
  import { untrack } from "svelte";

  import { ActAs, type ActAsView, CLOSED, optionId } from "./act-as.ts";
  import {
    ACT_ABOUT,
    ACT_BUTTON,
    ACT_HEADING,
    CHOSEN,
    LIST_LABEL,
    NOBODY_CHOSEN,
    NOBODY_YET,
    WHO_HELP,
    WHO_LABEL,
  } from "./act-as-words.ts";
  import { addressPieces } from "./acting.ts";
  import { isOutside, placeList, revealDrawn } from "./acting-dom.ts";
  import type { AdminUser } from "./admin-api.ts";
  import { actAs, type Context } from "./context.ts";
  import Icon from "./Icon.svelte";

  // The people and the context are the page's, read once, and never change.
  const props: { people: readonly AdminUser[]; context: Context } = $props();
  const people = untrack(() => props.people);
  const context = untrack(() => props.context);
  let view: ActAsView = $state(CLOSED);
  let field: HTMLInputElement | undefined = $state();
  let combo: HTMLDivElement | undefined = $state();
  let pop: HTMLDivElement | undefined = $state();
  let contents: HTMLDivElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();
  const who = new ActAs(people, {
    show: (next) => {
      view = next;
    },
    place: () => {
      void placeList(field, pop, contents);
    },
    reveal: (index) => {
      void revealDrawn(list, optionId(index));
    },
    focus: () => field?.focus(),
    act: (person) => {
      actAs(context, person);
    },
  });
  const chosenPieces = $derived(view.chosen === null ? [] : addressPieces(view.chosen.email));
</script>

<svelte:document onpointerdown={(event) => who.press(isOutside(event.target, combo))} />

<section class="part">
  <h2>{ACT_HEADING}</h2>
  <div class="stack">
    {#if people.length === 0}
      <p>{NOBODY_YET}</p>
    {:else}
      <p>{ACT_ABOUT}</p>
      <form class="form act-form" novalidate onsubmit={who.submit}>
        <div class="field">
          <label for="who">{WHO_LABEL}</label>
          <p class="soft" id="who-help">{WHO_HELP}</p>
          {#if view.wrong !== null}
            <p class="wrong" id="who-wrong"><Icon name="bad" /><span>{view.wrong}</span></p>
          {/if}
          <div class="combo" bind:this={combo}>
            <input
              bind:this={field}
              class="who-input"
              type="text"
              id="who"
              role="combobox"
              aria-autocomplete="list"
              aria-expanded={view.open && view.options.length > 0 ? "true" : "false"}
              aria-controls="who-list"
              aria-describedby={view.wrong === null ? "who-help" : "who-help who-wrong"}
              aria-invalid={view.wrong === null ? undefined : "true"}
              aria-activedescendant={view.marked >= 0 ? optionId(view.marked) : undefined}
              autocomplete="off"
              autocapitalize="none"
              spellcheck="false"
              inputmode="email"
              value={view.text}
              oninput={(event) => who.type(event.currentTarget.value)}
              onclick={who.click}
              onkeydown={who.key}
              onfocusout={who.close}
            />
            <span class="combo-down"><Icon name="down" /></span>
            <div class="pop" bind:this={pop} hidden={!view.open}>
              <!-- The field keeps the focus while an option is pressed (the pattern). -->
              <div
                bind:this={contents}
                onmousedown={(event) => event.preventDefault()}
                role="presentation"
              >
                <ul
                  bind:this={list}
                  class="options"
                  role="listbox"
                  id="who-list"
                  aria-label={LIST_LABEL}
                  tabindex="-1"
                  hidden={view.options.length === 0}
                >
                  {#each view.options as option, index (option.id)}
                    <li
                      class="option"
                      role="option"
                      id={optionId(index)}
                      aria-selected={index === view.marked ? "true" : "false"}
                      onclick={() => who.choose(index)}
                      onkeydown={who.key}
                    >
                      <span>
                        {option.before}{#if option.hit !== ""}<b class="hit">
                            {option.hit}
                          </b>{/if}{option.after}
                      </span>
                    </li>
                  {/each}
                </ul>
                {#if view.none !== null}
                  <p class="none">{view.none}</p>
                {/if}
              </div>
            </div>
          </div>
          <p role="status">
            {#if view.chosen === null}
              {NOBODY_CHOSEN}
            {:else}
              {CHOSEN}
              <strong>
                {#each chosenPieces as piece, index (index)}{#if index > 0}<wbr
                    />{/if}{piece}{/each}
              </strong>
            {/if}
          </p>
          <p class="hidden-text" role="status">{view.count}</p>
        </div>
        <div><button class="button" type="submit">{ACT_BUTTON}</button></div>
      </form>
    {/if}
  </div>
</section>
