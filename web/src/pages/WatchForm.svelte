<script lang="ts">
  // The watch's form at `/watches/new` and `/watches/{id}/change`, with the change page's removal
  // (E0.8-T03-S01, E0.12-T03-S02). Markup and wiring only (D120 11): its state is watch-form.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import Icon from "../Icon.svelte";
  import { focusOn, toField } from "../watch-fields.ts";
  import { WatchForm } from "../watch-form.ts";
  import { FAILED_HEADING, IDS, SIGN_IN, type WatchFormView } from "../watch-form-view.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  const form = new WatchForm(context, (next) => {
    view = next;
  });
  // Its heading, and the new form's link back, are drawn from the first (D260).
  let view: WatchFormView = $state(form.view);
  const find = (id: string): HTMLElement | null => document.querySelector(`#${id}`);
  // The number of the last focus moved, so that a view drawn again by a keystroke moves none.
  let applied = 0;
  $effect(() => {
    applied = focusOn(view.focus, find, applied);
  });
  void form.start();
</script>

{#if view.phase === "notFound"}
  <NotFound {context} />
{:else}
  <div class="watch-form" class:pending={view.phase === "unknown" || view.phase === "loading"}>
    {#if view.back}
      <a class="back" href={view.back.href}><Icon name="back" /><span>{view.back.text}</span></a>
    {:else}
      <!-- The line of the link back to the watch, held until its name is read. -->
      <span class="back" aria-hidden="true"></span>
    {/if}
    <div class="head">
      <h1 tabindex="-1">{view.heading}</h1>
      {#if view.phase === "signedOut"}
        <p class="lead">{view.prompt} {SIGN_IN.lead}</p>
        {#if view.error}
          <p role="alert">{view.error}</p>
        {/if}
        <button class="button main" type="button" onclick={form.signIn}>Sign in</button>
      {/if}
    </div>
    {#if view.phase === "failed"}
      <div class="note bad top" role="alert">
        <Icon name="bad" />
        <div>
          <strong>{FAILED_HEADING}</strong>
          <p>{view.error}</p>
        </div>
      </div>
      <!-- "Try again" is under its note, as on home and a watch's page (the architect, 2026-12-18). -->
      <button class="button main" type="button" onclick={form.again}>Try again</button>
    {/if}
    {#if view.phase === "unknown" || view.phase === "loading"}
      <!-- Its words for a screen reader alone, and only shapes drawn (D260). -->
      <p class="hidden-text" role="status">{view.loading}</p>
      <div class="waiting" aria-hidden="true">
        {#each [0, 1] as bone (bone)}
          <div class="bones">
            <div class="bone"></div>
            <div class="bone short"></div>
          </div>
        {/each}
      </div>
    {/if}
    {#if view.phase === "ready"}
      {#if view.problems.length > 0}
        <div class="note bad top" role="alert" tabindex="-1" id={IDS.problems}>
          <Icon name="bad" />
          <div>
            <strong>{view.problemsHeading}</strong>
            <ul class="problems">
              {#each view.problems as problem (problem.href)}
                <li>
                  <a
                    href={problem.href}
                    onclick={(event) => {
                      event.preventDefault();
                      toField(problem.field, find);
                    }}
                  >
                    {problem.text}
                  </a>
                </li>
              {/each}
            </ul>
          </div>
        </div>
      {/if}
      <form novalidate onsubmit={form.submit}>
        <div class="field">
          <label for={view.title.id}>{view.title.label}</label>
          <p class="soft" id={view.title.helpId}>{view.title.help}</p>
          {#if view.title.error}
            <p class="wrong" id={view.title.errorId}>
              <Icon name="bad" /><span>{view.title.error}</span>
            </p>
          {/if}
          <input
            type="text"
            id={view.title.id}
            name="title"
            autocomplete="off"
            value={view.title.value}
            aria-describedby={view.title.describedBy}
            aria-invalid={view.title.invalid}
            oninput={(event) => form.setField("title", event.currentTarget.value)}
          />
        </div>
        <fieldset aria-describedby="help-searches">
          <legend>Searches to follow</legend>
          <p class="soft help" id="help-searches">
            Search on the cruise line's own site, copy the address of the page with the results, and
            paste it here. Fill in one or both.
          </p>
          <details>
            <summary><Icon name="next" /><span>How do I find a search's address?</span></summary>
            <div class="inside">
              <ol class="steps">
                <li>
                  <span>
                    Open Celebrity's or Norwegian's own site, and search for the cruises you want:
                    where, when and how long.
                  </span>
                </li>
                <li>
                  <span>
                    When the results are on the screen, press the address at the top of your
                    browser. It starts with https.
                  </span>
                </li>
                <li>
                  <span>
                    Copy all of it, come back here, and paste it into that cruise line's box.
                  </span>
                </li>
              </ol>
              <p class="soft">It looks like this, only longer:</p>
              <p class="address">https://www.ncl.com/vacations?destinations=ALASKA</p>
            </div>
          </details>
          {#each view.urls as url (url.key)}
            <div class="field">
              <label for={url.id}>{url.label}</label>
              <p class="soft" id={url.helpId}>{url.help}</p>
              {#if url.error}
                <p class="wrong" id={url.errorId}><Icon name="bad" /><span>{url.error}</span></p>
              {/if}
              <textarea
                id={url.id}
                name={url.key}
                rows="2"
                inputmode="url"
                autocomplete="off"
                autocapitalize="none"
                spellcheck="false"
                value={url.value}
                aria-describedby={url.describedBy}
                aria-invalid={url.invalid}
                oninput={(event) => form.setField(url.key, event.currentTarget.value)}></textarea>
            </div>
          {/each}
        </fieldset>
        {#if view.notSaved}
          <div role="alert">
            <div class="note bad">
              <Icon name="bad" />
              <div>
                <strong>The watch was not saved</strong>
                <p>{view.notSaved}</p>
                {#if view.canSignIn}
                  <button class="button" type="button" onclick={form.signIn}>Sign in</button>
                {/if}
              </div>
            </div>
          </div>
        {/if}
        <div class="row">
          <button class="button main" type="submit" id={IDS.submit} aria-disabled={view.saving}>
            {view.saveText}
          </button>
          <a class="button" href={view.cancelHref}>Cancel</a>
        </div>
      </form>
      {#if view.removal}
        <div class="after-form">
          <section class="part">
            <h2>Remove this watch</h2>
            <div class="stack">
              {#if view.removal.asking}
                <div class="stack" role="group" aria-labelledby={IDS.question}>
                  <h3 id={IDS.question} tabindex="-1">{view.removal.question}</h3>
                  <p>You will get no more emails about it. You can make it again later.</p>
                  {#if view.removal.failed}
                    <div role="alert">
                      <div class="note bad">
                        <Icon name="bad" />
                        <div>
                          <strong>The watch was not removed</strong>
                          <p>{view.removal.failed}</p>
                        </div>
                      </div>
                    </div>
                  {/if}
                  <div class="row">
                    <button
                      class="button danger"
                      type="button"
                      id={IDS.remove}
                      aria-disabled={view.removal.busy}
                      onclick={form.remove}
                    >
                      {view.removal.yesText}
                    </button>
                    <button class="button main" type="button" onclick={form.keep}>
                      No, keep it
                    </button>
                  </div>
                </div>
              {:else}
                <p>You will be asked to confirm first.</p>
                <button class="button" type="button" id={IDS.ask} onclick={form.askToRemove}>
                  Remove this watch
                </button>
              {/if}
            </div>
          </section>
        </div>
      {/if}
    {/if}
  </div>
{/if}
