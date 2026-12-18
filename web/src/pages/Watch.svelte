<script lang="ts">
  // A watch's page at `/watches/{id}` (E0.8-T03-S01, E0.12-T03-S02), opened on its news. Markup and
  // wiring only (D120 11): its state is watch-page.ts's, its rows watch-news.ts's, and the folds
  // left open watch-folds.ts's, kept in the tab's `sessionStorage`.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import Icon from "../Icon.svelte";
  import Pieces from "../Pieces.svelte";
  import { Folds } from "../watch-folds.ts";
  import type { RowView } from "../watch-news.ts";
  import {
    FAILED_HEADING,
    LOADING_WORDS,
    NEWS_HEADING,
    SIGN_IN_HEADING,
    SIGN_IN_LEAD,
    UNKNOWN,
    WatchPage,
    type WatchPageView,
  } from "../watch-page.ts";
  import { takeSaved } from "../watch-saved.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: WatchPageView = $state(UNKNOWN);
  const page = new WatchPage(context, (next) => {
    view = next;
  });
  const folds = new Folds(() => globalThis.sessionStorage, page.id);
  // "Your changes are saved.", once, after the form saved this watch (D263): taken as the page starts.
  const saved = takeSaved(() => globalThis.sessionStorage, page.id);
  void page.start();
</script>

{#snippet facts(row: RowView)}
  <span class="name" id="{row.id}-name">{row.name}</span>
  <span class="facts" id="{row.id}-more">
    <span class="leaves"><Pieces words={row.departs} /></span>
    {#if row.tag}
      <span class="tag">
        <Icon name={row.tag.kind} /><span><Pieces words={row.tag.words} /></span>
      </span>
    {/if}
    {#if row.soft}
      <span class="soft"><Pieces words={row.soft} /></span>
    {/if}
    {#each row.lines as line, index (index)}
      <span>{line}</span>
    {/each}
  </span>
{/snippet}

{#snippet rows(list: readonly RowView[])}
  <ul class="rows sailings">
    {#each list as row (row.id)}
      <li>
        {#if row.href}
          <a
            class="over"
            href={row.href}
            aria-labelledby="{row.id}-name"
            aria-describedby="{row.id}-more"
          >
            {@render facts(row)}
          </a>
        {:else}
          <div class="over">{@render facts(row)}</div>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

{#if view.phase === "notFound"}
  <NotFound {context} />
{:else}
  <div class="watch-page" class:pending={view.phase === "unknown" || view.phase === "loading"}>
    {#if view.phase === "loading" || view.phase === "ready"}
      <a class="back" href="/"><Icon name="back" />Your watches</a>
    {:else}
      <!-- The link back's line, held so that nothing under it moves when it is drawn. -->
      <span class="back" aria-hidden="true"></span>
    {/if}
    {#if view.phase === "signedOut"}
      <div class="head">
        <h1 tabindex="-1">{SIGN_IN_HEADING}</h1>
        <p class="lead">{SIGN_IN_LEAD}</p>
        {#if view.error}
          <p role="alert">{view.error}</p>
        {/if}
        <button class="button main" type="button" onclick={page.signIn}>Sign in</button>
      </div>
    {:else if view.phase === "failed"}
      <div class="head">
        <h1 tabindex="-1">{FAILED_HEADING}</h1>
        <p class="lead" role="alert">{view.error}</p>
        <button class="button main" type="button" onclick={page.again}>Try again</button>
      </div>
    {:else}
      {#if view.phase === "unknown" || view.phase === "loading"}
        <!-- Its words for a screen reader alone, and only shapes drawn (D260). -->
        <p class="hidden-text" role="status">{LOADING_WORDS}</p>
        <div class="waiting" aria-hidden="true">
          <div class="head"><div class="bone title"></div></div>
          {#each [0, 1, 2, 3] as bone (bone)}
            <div class="bones">
              <div class="bone"></div>
              <div class="bone short"></div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="head">
          <h1 tabindex="-1">{view.title}</h1>
          {#if view.stopped}
            <div class="note calm stopped">
              <Icon name="wait" />
              <div>
                <strong><Pieces words={view.stopped} /></strong>
                <p>What you see here may be out of date.</p>
              </div>
            </div>
          {/if}
        </div>
        {#if saved}
          <div class="note good top" role="status">
            <Icon name="good" />
            <div><strong>{saved}</strong></div>
          </div>
        {/if}
        {#if view.error}
          <div class="note calm top" role="alert">
            <Icon name="bad" />
            <div>
              <p>{view.error}</p>
              {#if view.canSignIn}
                <button class="button" type="button" onclick={page.signIn}>Sign in</button>
              {/if}
            </div>
          </div>
        {/if}
        {#if view.top.length > 0}
          <div class="note calm top">
            <Icon name="bad" />
            <div>
              {#each view.top as line, index (index)}
                <p class:failed-check={line.failed}><Pieces words={line.words} /></p>
              {/each}
            </div>
          </div>
        {/if}
        {#if view.news.length > 0}
          <section class="part panel news">
            <h2>{NEWS_HEADING}</h2>
            <div class="stack dates">
              {#each view.news as day (day.day)}
                <div class="group">
                  <h3><Pieces words={day.heading} /></h3>
                  {@render rows(day.rows)}
                </div>
              {/each}
            </div>
          </section>
        {:else if view.answer}
          <section class="part">
            <h2>What changed</h2>
            <div class="stack">
              {#if view.answer.calm}
                <div class="note calm">
                  <Icon name="bad" />
                  <div>
                    {#each view.answer.lines as line, index (index)}
                      <p class:failed-check={line.failed}><Pieces words={line.words} /></p>
                    {/each}
                  </div>
                </div>
              {:else}
                {#each view.answer.lines as line, index (index)}
                  <p class:failed-check={line.failed}><Pieces words={line.words} /></p>
                {/each}
              {/if}
              {#if view.answer.last}
                <p class="soft"><Pieces words={view.answer.last} /></p>
              {/if}
            </div>
          </section>
        {/if}
        {#each view.lines as line (line.cruiseLine)}
          <section class="part">
            <h2>{line.name}</h2>
            <div class="stack">
              {#if line.state}
                <p class:failed-check={line.failed}><Pieces words={line.state} /></p>
              {/if}
              <details
                open={folds.isOpen(line.fold.name)}
                ontoggle={(event) => folds.toggled(line.fold.name, event.currentTarget.open)}
              >
                <summary><Icon name="next" /><span>{line.fold.label}</span></summary>
                <div class="inside">
                  {#if line.rows.length > 0}
                    {@render rows(line.rows)}
                  {/if}
                  {#if line.gone}
                    {@const gone = line.gone}
                    <details
                      open={folds.isOpen(gone.name)}
                      ontoggle={(event) => folds.toggled(gone.name, event.currentTarget.open)}
                    >
                      <summary><Icon name="next" /><span>{gone.label}</span></summary>
                      <div class="inside">{@render rows(gone.rows)}</div>
                    </details>
                  {/if}
                  <div class="tight">
                    <p><a class="outside" href={line.url} rel="noreferrer">{line.outside}</a></p>
                    <details
                      open={folds.isOpen(line.address.name)}
                      ontoggle={(event) =>
                        folds.toggled(line.address.name, event.currentTarget.open)}
                    >
                      <summary><Icon name="next" /><span>{line.address.label}</span></summary>
                      <div class="inside"><p class="address">{line.url}</p></div>
                    </details>
                  </div>
                </div>
              </details>
            </div>
          </section>
        {/each}
        <div class="foot">
          <a class="button" href={view.changeHref}>Change or remove this watch</a>
        </div>
      {/if}
    {/if}
  </div>
{/if}
