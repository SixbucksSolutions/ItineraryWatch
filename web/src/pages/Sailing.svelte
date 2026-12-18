<script lang="ts">
  // A sailing's page at `/sailings/{id}` (E0.8-T03-S02, E0.8-T06-S01), in the mock's design
  // (E0.12-T03-S03). Markup and wiring only (D120 11): its state is sailing.ts's, and its "Not
  // found" is NotFound.svelte itself.
  import { type Snippet, untrack } from "svelte";

  import type { Context } from "../context.ts";
  import Icon from "../Icon.svelte";
  import { LOADING, Sailing, SAILING_WORDS, type SailingView } from "../sailing.ts";
  import type { Chunk, Place } from "../sailing-changes.ts";
  import type { ChangeView, DayView, Words } from "../sailing-parts.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: SailingView = $state(LOADING);
  const sailing = new Sailing(context, (next) => {
    view = next;
  });
  void sailing.start();
</script>

{#snippet words(parts: Words)}
  {#each parts as part, index (index)}
    {#if part.kind === "text"}{part.text}{:else if part.kind === "date"}<time datetime={part.date}>
        {part.date}
      </time>{:else if part.kind === "day"}<span class="wd">
        {part.weekday} <time datetime={part.date}>{part.date}</time>
      </span>{:else}<span class={part.className}>
        <time datetime={part.date}>{part.date}</time> <span class="nb">{part.time}</span>
      </span>{/if}
  {/each}
{/snippet}

{#snippet day(weekday: string, date: string)}
  <span class="wd">{weekday} <time datetime={date}>{date}</time></span>
{/snippet}

{#snippet times(list: readonly Chunk[])}
  <span class="times">
    {#each list as chunk, index (chunk.verb)}{#if index > 0}{" "}{/if}<span
        class="chunk"
        class:out={chunk.out}
      >
        {chunk.verb} <b>{chunk.time}</b>
      </span>{:else}<span class="none">{SAILING_WORDS.noTimes}</span>{/each}
  </span>
{/snippet}

{#snippet place(where: Place)}
  <span class="where">{where.name}</span>
  {#if where.times !== null}
    {@render times(where.times)}
  {/if}
{/snippet}

{#snippet changes(list: readonly ChangeView[], level: number)}
  <ul class="changes">
    {#each list as change, index (index)}
      <li>
        <svelte:element this={level === 3 ? "h3" : "h4"}>
          {change.head}{#if change.on}{" "}<span class="when">
              on {@render day(change.on.weekday, change.on.date)}
            </span>{/if}
        </svelte:element>
        <dl class="wasnow">
          {#if change.was.length > 0}
            <dt class="was">Was</dt>
            <dd class="was">
              {#each change.was as where, at (at)}<span>{@render place(where)}</span>{/each}
            </dd>
          {/if}
          {#if change.now.length > 0}
            <dt class="now">Now</dt>
            <dd class="now">
              {#each change.now as where, at (at)}<span>{@render place(where)}</span>{/each}
            </dd>
          {/if}
        </dl>
      </li>
    {/each}
  </ul>
{/snippet}

{#snippet days(list: readonly DayView[])}
  <ol class="days">
    {#each list as one (one.number)}
      <li class={one.className}>
        <span class="rail" aria-hidden="true"></span>
        <div class="body">
          <p class="date"><b>Day {one.number}</b> {@render day(one.weekday, one.date)}</p>
          {#if one.tag}
            <span class={one.tag.className}>
              <Icon name="changed" /><span>{one.tag.text}</span>
            </span>
          {/if}
          {#each one.stops as stop, index (index)}
            {#if stop.kind === "sea"}
              <p class="sea">At sea</p>
            {:else}
              <div class={stop.className}>
                <p class="place">
                  {stop.name}{#if stop.kind === "scenic"}<span class="seen">
                      {SAILING_WORDS.scenic}
                    </span>{/if}
                </p>
                {@render times(stop.times)}
              </div>
            {/if}
          {/each}
          {#each one.before as was, index (index)}
            <p class="before">
              <span>Was: {was.name}</span>{#if was.times !== null}{" "}{@render times(
                  was.times,
                )}{/if}
            </p>
          {/each}
        </div>
      </li>
    {/each}
  </ol>
{/snippet}

{#snippet fold(summary: string, inside: Snippet)}
  <details>
    <summary><Icon name="next" /><span>{summary}</span></summary>
    <div class="inside">{@render inside()}</div>
  </details>
{/snippet}

{#snippet page()}
  {#if view.kind === "loading"}
    <!-- The words are a screen reader's alone, and only shapes are drawn, after 250ms (D260). The
       part holds the first screen's height, so that nothing moves when the sailing comes. -->
    <p class="hidden-text" role="status">{SAILING_WORDS.loading}</p>
    <div class="waiting holds-screen" aria-hidden="true">
      <div class="head">
        <div class="bone title"></div>
      </div>
      {#each [0, 1, 2, 3] as shape (shape)}
        <div class="bones">
          <div class="bone"></div>
          <div class="bone short"></div>
        </div>
      {/each}
    </div>
  {:else if view.kind === "signIn"}
    <div class="head">
      <h1 tabindex="-1">{SAILING_WORDS.signIn}</h1>
      <p class="lead">{SAILING_WORDS.comeBack}</p>
      <button class="button main" type="button" onclick={sailing.signIn}>Sign in</button>
      {#if view.error}
        <p role="alert">{view.error}</p>
      {/if}
    </div>
  {:else if view.kind === "failed"}
    <div class="head">
      <h1 tabindex="-1">{SAILING_WORDS.failed}</h1>
      <p class="lead" role="alert">{view.error}</p>
      {#if view.canSignIn}
        <button class="button main" type="button" onclick={sailing.signIn}>Sign in</button>
      {:else}
        <button class="button main" type="button" onclick={sailing.again}>Try again</button>
      {/if}
    </div>
  {:else if view.kind === "found"}
    {@const found = view}
    <a class="back" href="/"><Icon name="back" />Your watches</a>
    <div class="head">
      <h1 tabindex="-1">{view.ship}</h1>
      <p class="lead">
        Departs {@render day(view.departs.weekday, view.departs.date)}{#if view.returns}<br
          />Returns
          {@render day(view.returns.weekday, view.returns.date)}{/if}
      </p>
      <p class="soft">{@render words(view.status)}</p>
    </div>
    {#if view.gone}
      <section class={view.gone.className}>
        <h2>No longer listed</h2>
        <div class="stack">
          <p class="lead">{@render words(view.gone.words)}</p>
          <p>{SAILING_WORDS.lastOne}</p>
        </div>
      </section>
    {/if}
    {#if view.top?.kind === "changed"}
      <section class={view.top.className}>
        <h2>What changed on <time datetime={view.top.date}>{view.top.date}</time></h2>
        <div class="stack">{@render changes(view.top.changes, 3)}</div>
      </section>
    {:else if view.top?.kind === "same"}
      <section class="part">
        <h2>What changed</h2>
        <div class="stack">
          <p>
            The itinerary stayed the same from <time datetime={view.top.from}>{view.top.from}</time>
            to
            <time datetime={view.top.to}>{view.top.to}</time>.
          </p>
        </div>
      </section>
    {/if}
    <section class="part">
      <h2>Day by day</h2>
      <div class="stack">
        <p class="soft">{view.itinerary}<br />{SAILING_WORDS.timesLocal}</p>
        {@render days(view.days)}
      </div>
    </section>
    <div class="folds">
      {#if view.earlier.kind === "one"}
        {@const earlier = view.earlier}
        {#snippet one()}
          <p class="soft">{@render words(earlier.read)}</p>
          {@render days(earlier.days)}
        {/snippet}
        {@render fold(earlier.summary, one)}
      {:else if view.earlier.kind === "many"}
        {@const earlier = view.earlier}
        {#snippet many()}
          <ol class="timeline">
            {#each earlier.versions as version (version.number)}
              <li>
                <h3>{version.heading} <time datetime={version.date}>{version.date}</time></h3>
                {#if version.changes.length > 0}
                  {@render changes(version.changes, 4)}
                {:else}
                  <p>{version.title}</p>
                {/if}
                {#snippet whole()}
                  <p class="soft">{@render words(version.read)}</p>
                  {@render days(version.days)}
                {/snippet}
                {@render fold(version.fold, whole)}
              </li>
            {/each}
          </ol>
        {/snippet}
        {@render fold(earlier.summary, many)}
      {/if}
      {#snippet more()}
        <div class="stack">
          {#if found.listed.length > 0}
            <p>{@render words(found.listed)}</p>
          {/if}
          {#if found.code !== null}
            <p>{found.code}</p>
          {/if}
          {#each found.searches as search, index (index)}
            <div class="tight wide">
              <p><a class="outside" href={search.url} rel="noreferrer">{search.words}</a></p>
              {#snippet address()}
                <p class="address">{search.url}</p>
              {/snippet}
              {@render fold(SAILING_WORDS.address, address)}
            </div>
          {/each}
        </div>
      {/snippet}
      {@render fold(SAILING_WORDS.more, more)}
    </div>
  {/if}
{/snippet}

<!-- The one "Not found" page is drawn bare; every other state is the sailing page's own. -->
{#if view.kind === "notFound"}
  <NotFound {context} />
{:else}
  <div class="sailing-page">{@render page()}</div>
{/if}
