<script lang="ts">
  // The home page at `/` (E0.8-T01-S01, E0.8-T02-S01, E0.12-T03-S01), in the mock's design.
  // Markup and wiring only (D120 11): its state, its words for each watch and its branches are
  // home.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { headingOf, Home, type HomeView, UNKNOWN } from "../home.ts";
  import { newsWords } from "../home-rows.ts";
  import Icon from "../Icon.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: HomeView = $state(UNKNOWN);
  const home = new Home(context, (next) => {
    view = next;
  });
  void home.start();
</script>

{#if view.kind === "unknown"}
  <div class="pending"></div>
{:else if view.kind === "signedOut"}
  <section class="hero">
    <h1>Know when a cruise itinerary changes</h1>
    <p class="lead">
      ItineraryWatch reads your cruise searches once a day, and emails you when something is
      different.
    </p>
    {#if view.canSignIn}
      <button class="button main" type="button" onclick={home.signIn}>Sign in</button>
    {/if}
    {#if view.error}
      <div class="note calm" role="alert">
        <Icon name="bad" />
        <div><p>{view.error}</p></div>
      </div>
    {/if}
    <p class="soft">Accounts are by invitation, from the person who runs this ItineraryWatch.</p>
  </section>
  <section class="part panel news">
    <h2>A change, for example</h2>
    <div class="stack">
      <ul class="changes">
        <li>
          <h3>
            A different port <span class="when">
              on <span class="wd">Sunday <time datetime="2028-01-16">2028-01-16</time></span>
            </span>
          </h3>
          <dl class="wasnow">
            <dt class="was">Was</dt>
            <dd class="was">
              <span class="where">Cozumel, Mexico</span>
              <span class="times">
                <span class="chunk">Arrives <b>8:00am</b></span>
                <span class="chunk out">Departs <b>5:00pm</b></span>
              </span>
            </dd>
            <dt class="now">Now</dt>
            <dd class="now">
              <span class="where">George Town, Grand Cayman</span>
              <span class="times">
                <span class="chunk">Arrives <b>8:00am</b></span>
                <span class="chunk out">Departs <b>4:00pm</b></span>
              </span>
            </dd>
          </dl>
        </li>
      </ul>
    </div>
  </section>
  <section class="part">
    <h2>How it works</h2>
    <div class="stack">
      <ol class="steps">
        <li>
          <div>
            <h3>Make a watch</h3>
            <p>
              Give it a name, and the address of a search on Celebrity Cruises, Norwegian Cruise
              Line or both.
            </p>
          </div>
        </li>
        <li>
          <div>
            <h3>It is read once a day</h3>
            <p>Every sailing in the search is kept, with each change to its itinerary.</p>
          </div>
        </li>
        <li>
          <div>
            <h3>You get an email when something changes</h3>
            <p>
              It tells you when a sailing appears, is no longer listed, or has different ports or
              times. Its link shows you what changed.
            </p>
          </div>
        </li>
      </ol>
      <p class="soft">
        ItineraryWatch is open source, and each one is run by its owner for the people they invite.
      </p>
    </div>
  </section>
{:else}
  <!-- Every signed-in state keeps the heading (D260): a failure is its lead, with "Try again". -->
  <div class="head split">
    <div class="tight">
      <h1>{headingOf(view)}</h1>
      {#if view.kind === "failed"}
        <p class="lead">{view.error}</p>
        <button class="button main" type="button" onclick={home.again}>Try again</button>
      {/if}
      {#if view.kind === "watches" && view.stoppedSince === null}
        <p class="soft">You get an email when something changes.</p>
      {/if}
    </div>
    {#if view.kind === "watches" && view.stoppedSince !== null}
      <div class="note calm stopped">
        <Icon name="wait" />
        <div>
          <strong>
            ItineraryWatch has not checked since <time datetime={view.stoppedSince}>
              {view.stoppedSince}
            </time>.
          </strong>
          <p>What you see here may be out of date.</p>
        </div>
      </div>
    {/if}
    {#if view.kind === "watches"}
      <a class="button" href="/watches/new">Make a new watch</a>
    {/if}
  </div>
  {#if view.kind === "loading"}
    <div class="waiting pending" role="status">
      <p class="hidden-text">Loading your watches</p>
      {#each [0, 1, 2, 3] as n (n)}
        <div class="bones">
          <div class="bone"></div>
          <div class="bone short"></div>
        </div>
      {/each}
    </div>
  {:else if view.kind === "empty"}
    <section class="part">
      <h2>You have no watches yet</h2>
      <div class="stack">
        <p>
          A watch follows a cruise search for you. It is read once a day, and you get an email when
          a sailing appears, changes or is no longer listed.
        </p>
        <ol class="steps">
          <li>
            <span>
              Search for cruises on Celebrity's or Norwegian's own site, as you would to book one.
            </span>
          </li>
          <li><span>Copy the address of the page with the results.</span></li>
          <li><span>Come back here, press the button below, and paste it.</span></li>
        </ol>
        <a class="button main" href="/watches/new">Make your first watch</a>
      </div>
    </section>
  {:else if view.kind === "watches"}
    <ul class="rows watches">
      {#each view.rows as row, n (row.href)}
        <li>
          <a
            class="over"
            href={row.href}
            aria-labelledby="watch-{n}"
            aria-describedby="watch-{n}-more"
          >
            <h2 class="name" id="watch-{n}">{row.title}</h2>
            <span class="facts" id="watch-{n}-more">
              {#if row.news}
                <span class="tag"><Icon name="changed" /><span>{newsWords(row.news)}</span></span>
                <span>
                  The newest on <time datetime={row.news.newest}>{row.news.newest}</time>.
                </span>
              {/if}
              {#each row.lines as line, l (l)}
                <span class:failed-check={line.failed}>
                  {#each line.words as part, p (p)}{#if typeof part === "string"}{part}{:else}<time
                        datetime={part.day}
                      >
                        {part.day}
                      </time>{/if}{/each}
                </span>
              {/each}
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
{/if}
