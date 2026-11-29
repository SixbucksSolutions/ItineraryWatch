/**
 * The demo page's HTML (E0.1-T04-S01): both cruise lines side by side, each by plain fetch and by
 * Browser Rendering, and where the Worker's requests come from, all from one run of the probes.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - Everything here MUST be pure: it renders a run it is given and never fetches or loads.
 * - Every value from a report MUST be escaped, through `html` (backend/src/demo/html.ts).
 * - The page MUST NOT load anything: no external asset, no image, no request of its own. Its one
 *   script MUST only rewrite each `<time>` to `h:mmam` in the viewer's zone, and MUST run only by
 *   the response's CSP nonce.
 * - The page MUST NOT refresh itself: no `<meta http-equiv="refresh">` and no script that reloads.
 */

import type { ProbeReport, ResultSummary, ShipCount, Subrequest } from "../probe/report";
import type { AkamaiFacts, WhereReport } from "../probe/where";
import { html } from "./html";
import type { Html, SafeHtml } from "./html";

/** Where the verdict for D15 lives. */
export const VERDICT_URL =
  "https://github.com/SixbucksSolutions/ItineraryWatch/blob/main/docs/reach.md";

/** How many of a report's first results the page lists. */
export const SHOWN_RESULTS = 5;

/** One probe's result on this load: its report, or why it gave none. */
export type Settled<T> =
  { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: string };

/** Everything one load of the page ran. */
export interface DemoRun {
  /** When the run started, ISO 8601 in UTC. */
  readonly startedAt: string;
  readonly celebrity: Settled<ProbeReport>;
  readonly celebrityBrowser: Settled<ProbeReport>;
  readonly norwegian: Settled<ProbeReport>;
  readonly norwegianBrowser: Settled<ProbeReport>;
  readonly where: Settled<WhereReport>;
}

type Rows = readonly (readonly [string, Html])[];

/** An ISO time as `h:mmam` in UTC, the text a `<time>` shows until the page's script rewrites it. */
export function utcClock(iso: string): string | null {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) {
    return null;
  }
  const hours = at.getUTCHours();
  const minutes = String(at.getUTCMinutes()).padStart(2, "0");
  return `${String(hours % 12 || 12)}:${minutes}${hours < 12 ? "am" : "pm"} UTC`;
}

/** A `<time>` for an ISO time, which the page's script rewrites to the viewer's zone. */
function time(iso: string): SafeHtml {
  const clock = utcClock(iso);
  return clock === null ? html`${iso}` : html`<time datetime="${iso}">${clock}</time>`;
}

/** A value, or a word saying it is missing. */
function orNone(value: string | number | null, none = "None"): SafeHtml {
  return value === null ? html`<span class="none">${none}</span>` : html`${value}`;
}

/** A value as code, such as a URL or a header's value, or a word saying it is missing. */
function code(value: string | null, none = "None"): SafeHtml {
  return value === null ? html`<span class="none">${none}</span>` : html`<code>${value}</code>`;
}

/** A definition list of label and value pairs. */
function facts(rows: Rows): SafeHtml {
  return html`<dl>
    ${rows.map(
      ([label, value]) =>
        html`<dt>${label}</dt>
          <dd>${value}</dd>`,
    )}
  </dl>`;
}

function outcomeTag(outcome: "read" | "failed"): SafeHtml {
  return html`<span class="tag ${outcome}">${outcome === "read" ? "Read" : "Failed"}</span>`;
}

function count(report: ProbeReport): SafeHtml {
  if (report.count === null) {
    return orNone(null, "Not read");
  }
  const { value, unit } = report.count;
  return unit === "unknown" ? html`${value}, unit unknown` : html`${value} ${unit}`;
}

function market(report: ProbeReport): SafeHtml {
  if (report.market === null) {
    return orNone(null, "Not given");
  }
  const { country, currency } = report.market;
  return html`Country ${orNone(country, "not given")}, currency ${orNone(currency, "not given")}`;
}

function results(list: readonly ResultSummary[] | null): SafeHtml {
  if (list === null) {
    return html``;
  }
  if (list.length === 0) {
    return html`<h4>First results</h4>
      <p>None.</p>`;
  }
  const shown = list.slice(0, SHOWN_RESULTS);
  const more =
    list.length > shown.length
      ? html`<p class="small">The first ${shown.length} of ${list.length}.</p>`
      : html``;
  const rows = shown.map(
    (result) =>
      html`<tr>
        <td>${result.ship}</td>
        <td>${orNone(result.departureDate, "No date")}</td>
        <td>
          ${code(result.itineraryCode)}${result.title === null ? "" : html`<br />${result.title}`}
        </td>
      </tr>`,
  );
  return html`<h4>First results</h4>
    <table>
      <thead>
        <tr>
          <th>Ship</th>
          <th>Departs</th>
          <th>Itinerary</th>
        </tr>
      </thead>
      <tbody>
        ${rows}
      </tbody>
    </table>
    ${more}`;
}

function perShip(list: readonly ShipCount[] | null): SafeHtml {
  if (list === null || list.length === 0) {
    return html``;
  }
  const items = list.map((ship) => {
    const shipCode = ship.shipCode === null ? "" : html` (<code>${ship.shipCode}</code>)`;
    return html`<li>${ship.ship}${shipCode}: ${ship.count}</li>`;
  });
  return html`<h4>Per ship</h4>
    <ul>
      ${items}
    </ul>`;
}

function subrequests(list: readonly Subrequest[]): SafeHtml {
  if (list.length === 0) {
    return html``;
  }
  const items = list.map((sub) => {
    const reason = sub.reason === null ? "" : html`, <code>${sub.reason}</code>`;
    return html`<li>
      ${outcomeTag(sub.outcome)} HTTP ${orNone(sub.http.status)}${reason}:
      <code>${sub.url}</code>
    </li>`;
  });
  return html`<h4>Requests after the search</h4>
    <ul>
      ${items}
    </ul>`;
}

function notes(list: readonly string[]): SafeHtml {
  if (list.length === 0) {
    return html``;
  }
  return html`<h4>Notes</h4>
    <ul class="small">
      ${list.map((note) => html`<li>${note}</li>`)}
    </ul>`;
}

function browserSaw(report: ProbeReport): SafeHtml {
  const seen = report.browser;
  if (seen === null) {
    return html``;
  }
  const webdriver =
    seen.webdriver === null ? orNone(null, "Not read") : code(String(seen.webdriver));
  return html`<h4>What the browser saw</h4>
    ${facts([
      ["Page title", orNone(seen.title)],
      ["navigator.webdriver", webdriver],
      ["Final URL", code(seen.finalUrl)],
      ["User-Agent", code(seen.userAgent, "Not read")],
      ["Watched responses", seen.watchedResponses],
    ])}`;
}

function panelHeading(lineName: string, methodName: string): SafeHtml {
  return html`<h3>${lineName}, ${methodName}</h3>`;
}

/** One cell of the grid: what one probe read, or why it could not. */
function panel(lineName: string, methodName: string, settled: Settled<ProbeReport>): SafeHtml {
  if (!settled.ok) {
    return html`<section class="panel failed">
      ${panelHeading(lineName, methodName)}
      <p>${outcomeTag("failed")} No report</p>
      <p>${settled.error}</p>
    </section>`;
  }
  const report = settled.value;
  return html`<section class="panel ${report.outcome}">
    ${panelHeading(lineName, methodName)}
    <p>
      ${outcomeTag(report.outcome)}
      ${report.reason === null ? "" : html`<code>${report.reason}</code>`}
    </p>
    <p>${report.detail}</p>
    ${facts([
      ["HTTP status", orNone(report.http.status)],
      ["Server", code(report.http.server)],
      ["Content type", code(report.http.contentType)],
      ["Cache status", code(report.http.cacheStatus)],
      ["Count", count(report)],
      ["Market", market(report)],
      ["Fetched at", time(report.fetchedAt)],
      ["Request URL", code(report.requestUrl)],
    ])}
    ${browserSaw(report)} ${results(report.results)} ${perShip(report.perShip)}
    ${subrequests(report.subrequests)} ${notes(report.notes)}
  </section>`;
}

/** One part of the where report: its facts, or the error that kept it from being read. */
function wherePart(heading: string, rows: Rows | null, error: string | null): SafeHtml {
  const body =
    rows === null
      ? html`<p>${outcomeTag("failed")} ${error ?? "It could not be read."}</p>`
      : facts(rows);
  return html`<div class="part">
    <h3>${heading}</h3>
    ${body}
  </div>`;
}

function akamaiRows(echo: AkamaiFacts): Rows {
  return [
    ["Client IP", code(echo.clientIp)],
    ["Location", orNone(echo.location)],
    ["Network", orNone(echo.network)],
    ["Echoed X-Forwarded-For", code(echo.xForwardedFor)],
  ];
}

function whereSection(settled: Settled<WhereReport>): SafeHtml {
  const heading = html`<h2>Where the Worker's requests come from</h2>`;
  if (!settled.ok) {
    return html`<section class="where">
      ${heading}
      <p>${outcomeTag("failed")} ${settled.error}</p>
    </section>`;
  }
  const where = settled.value;
  const noXff = where.akamaiWithoutXff;
  const httpbin = where.httpbin;
  const egress = where.egress;
  const incoming: Rows = [
    ["Data centre", code(where.incoming.colo, "Not given")],
    ["Country", code(where.incoming.country, "Not given")],
  ];
  const trace: Rows | null =
    egress === null
      ? null
      : [
          ["IP", code(egress.ip)],
          ["Data centre", code(egress.colo)],
          ["Location", code(egress.loc)],
          ["WARP", code(egress.warp)],
        ];
  const withoutXff: Rows | null =
    noXff === null
      ? null
      : [...akamaiRows(noXff), ["X-Forwarded-For arrived anyway", noXff.xffArrived ? "Yes" : "No"]];
  const echoed: Rows | null =
    httpbin === null
      ? null
      : [
          ["Origin, the forwarded chain", code(httpbin.origin)],
          ...Object.entries(httpbin.values).map(
            ([name, value]) => [name, code(value, "Not received")] as const,
          ),
          ["Header names received", httpbin.headerNames.map((name) => html`<code>${name}</code> `)],
        ];
  return html`<section class="where">
    ${heading}
    <p>Read at ${time(where.fetchedAt)}. This part calls no cruise line.</p>
    <div class="parts">
      ${wherePart("The request that reached the Worker", incoming, null)}
      ${wherePart("Cloudflare's trace of the Worker's request", trace, where.egressError)}
      ${wherePart(
        "Akamai's echo",
        where.akamai === null ? null : akamaiRows(where.akamai),
        where.akamaiError,
      )}
      ${wherePart(
        "Akamai's echo, with X-Forwarded-For deleted",
        withoutXff,
        where.akamaiWithoutXffError,
      )}
      ${wherePart("httpbin's echo", echoed, where.httpbinError)}
    </div>
    ${notes(where.notes)}
  </section>`;
}

/** The whole page for one run. `nonce` is the response's CSP nonce, for its style and its script. */
export function renderDemo(run: DemoRun, nonce: string): string {
  return html`<!doctype html>
    <html lang="en">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="robots" content="noindex" />
        <meta name="referrer" content="no-referrer" />
        <title>ItineraryWatch reach demo</title>
        <style nonce="${nonce}">
          :root {
            color-scheme: light dark;
            --ink: #1d1d1f;
            --muted: #5f6368;
            --paper: #ffffff;
            --line: #d0d4da;
            --read: #136f3a;
            --read-bg: #e6f4ea;
            --failed: #a5281b;
            --failed-bg: #fce8e6;
          }
          @media (prefers-color-scheme: dark) {
            :root {
              --ink: #e8eaed;
              --muted: #a0a4aa;
              --paper: #17181a;
              --line: #3c4043;
              --read: #81c995;
              --read-bg: #0f2e1b;
              --failed: #f28b82;
              --failed-bg: #3b1512;
            }
          }
          body {
            margin: 0 auto;
            max-width: 1400px;
            padding: 16px;
            background: var(--paper);
            color: var(--ink);
            font:
              15px/1.45 system-ui,
              sans-serif;
          }
          a {
            color: inherit;
          }
          h1 {
            font-size: 1.5rem;
            margin: 0 0 0.5rem;
          }
          h2 {
            font-size: 1.2rem;
            margin: 2rem 0 0.75rem;
          }
          h3 {
            font-size: 1.05rem;
            margin: 0 0 0.5rem;
          }
          h4 {
            font-size: 0.95rem;
            margin: 1rem 0 0.25rem;
          }
          code {
            font-size: 0.85em;
            overflow-wrap: anywhere;
          }
          .grid {
            display: grid;
            grid-template-columns: 1fr 1fr;
            gap: 12px;
          }
          .colhead {
            font-weight: 600;
            color: var(--muted);
          }
          .panel,
          .part {
            border: 1px solid var(--line);
            border-radius: 8px;
            padding: 12px;
            min-width: 0;
          }
          .panel.read {
            border-left: 6px solid var(--read);
          }
          .panel.failed {
            border-left: 6px solid var(--failed);
          }
          .tag {
            display: inline-block;
            padding: 0 8px;
            border-radius: 4px;
            font-weight: 700;
          }
          .tag.read {
            color: var(--read);
            background: var(--read-bg);
          }
          .tag.failed {
            color: var(--failed);
            background: var(--failed-bg);
          }
          .none {
            color: var(--muted);
          }
          .small {
            font-size: 0.85rem;
            color: var(--muted);
          }
          dl {
            display: grid;
            grid-template-columns: max-content 1fr;
            gap: 2px 12px;
            margin: 0.5rem 0;
          }
          dt {
            color: var(--muted);
          }
          dd {
            margin: 0;
            min-width: 0;
            overflow-wrap: anywhere;
          }
          table {
            border-collapse: collapse;
            width: 100%;
          }
          th,
          td {
            text-align: left;
            vertical-align: top;
            padding: 2px 8px 2px 0;
            border-bottom: 1px solid var(--line);
          }
          .parts {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
            gap: 12px;
          }
          @media (max-width: 800px) {
            .grid {
              grid-template-columns: 1fr;
            }
            .colhead {
              display: none;
            }
          }
        </style>
      </head>
      <body>
        <header>
          <h1>ItineraryWatch reach demo</h1>
          <p>
            What the deployed Worker reads from each cruise line's search, by a plain fetch and
            through Browser Rendering, and where its requests come from. Loading this page ran each
            probe once, just now, with no retries. The page does not refresh itself; loading it
            again runs every probe again.
          </p>
          <p>The verdict for D15 is in <a href="${VERDICT_URL}">docs/reach.md</a>.</p>
          <p>The run started at ${time(run.startedAt)}.</p>
        </header>
        <main>
          <h2>Both lines, both ways</h2>
          <div class="grid">
            <div class="colhead">Plain fetch</div>
            <div class="colhead">Browser Rendering</div>
            ${panel("Celebrity", "plain fetch", run.celebrity)}
            ${panel("Celebrity", "Browser Rendering", run.celebrityBrowser)}
            ${panel("Norwegian", "plain fetch", run.norwegian)}
            ${panel("Norwegian", "Browser Rendering", run.norwegianBrowser)}
          </div>
          ${whereSection(run.where)}
        </main>
        <!-- The page's one script, and all it does: rewrite each time to h:mmam in the viewer's zone. -->
        <script nonce="${nonce}">
          for (const element of document.querySelectorAll("time[datetime]")) {
            const at = new Date(element.getAttribute("datetime"));
            if (!Number.isNaN(at.getTime())) {
              const hours = at.getHours();
              const minutes = String(at.getMinutes()).padStart(2, "0");
              element.textContent =
                String(hours % 12 || 12) + ":" + minutes + (hours < 12 ? "am" : "pm");
            }
          }
        </script>
      </body>
    </html>`.toString();
}
