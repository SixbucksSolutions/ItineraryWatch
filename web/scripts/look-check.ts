// The look check (E0.12-T02-S02): the mock's `check.mjs` written again against the built app.
// RFC 2119 keywords; the capitals are load-bearing.
//
// Run on the agentspace host, from `web/`, after `npm run build`:
//
//   node scripts/look-check.ts [--page <path>] [--session <session>] [--state <state>] [--plant <fault>]
//
// It serves `dist/` with Vite's preview, on this machine alone, with the headers `dist/_headers`
// gives every response, the Content Security Policy among them, as Cloudflare would. It opens each
// page in Chromium at each of `look.ts`' sizes, light and dark, measures it (`look-measure.ts`), and
// prints every finding (`look.ts`' `findings`), and every target and broken word it does not count
// yet (D250). It exits 1 on any finding, and 0 when there is none.
//
// - **It runs on the host only, never in CI** (the epic): v0.12 adds no browser to CI. The browser
//   is the host's Chromium headless shell, revision 1259, in `~/.cache/ms-playwright`, which
//   `playwright-core` 1.66.0 names; it is launched with the fonts and libraries the mock's tools
//   unpacked, read-only. No browser is downloaded into the repository.
// - **Every request to another origin is answered 503, with no body**, so nothing leaves the host.
//   Clerk's package, `@clerk/clerk-js` 6.50.1, then loads with no session, as when its Frontend API
//   is down, and each page is drawn signed out, "Sign in" included: the shell and today's signed-out
//   pages are what is checked. Refusing the request outright does the same after about 3 seconds of
//   Clerk's retries.
// - **The signed-in shell is checked on an admin's home page, through the measuring tool's fakes**
//   (E0.12-T02-S01, D246), with no fake of its own: a build with a made-up `pk_live_` key
//   (`measure-build.ts`), made in a folder of its own and removed by its exact path (D227), served
//   by `measure-server.ts`, with the API's and Clerk's origins answered by `measure-intercept.ts`
//   through the Chrome DevTools Protocol's Fetch domain, unthrottled. A request no fake answers is
//   refused and is a finding; the build's Content Security Policy lets the page reach no other
//   origin.
// - **A page drawn while an admin acts as another user** (`look-acting.ts`, E0.12-T03-S05) gets
//   the acted user in the tab's `sessionStorage` before the page's own scripts run, through the
//   Chrome DevTools Protocol; every other page gets it empty (`load`).
// - **A page drawn in a state** (`look-states.ts`, E0.12-T04-S02) is loaded until its state is
//   drawn, not until the network is quiet, since a loading page's reads are never answered; the
//   state's name is set before it loads, for its fixture, and `--state` checks its pages alone.
// - **`--plant <fault>` plants one fault of a kind in every page before it is measured**, so that a
//   pass is believed only once each kind has been seen to fail (`PLANTS`).
import { readFileSync } from "node:fs";
import process from "node:process";
import { parseArgs } from "node:util";

import { type Browser, chromium, type Page } from "playwright-core";
import { preview } from "vite";

import { findings, heightOf, type PageSpec, type Size, SIZES, uncounted } from "./look.ts";
import { storageOf } from "./look-acting.ts";
import { measureBroken, measureLayout, measureTargets, measureTexts } from "./look-measure.ts";
import { PAGES } from "./look-pages.ts";
import { PLANTS, plantMarkup, plantStyle } from "./look-plant.ts";
import { checkRules, RULE_PLANTS } from "./look-rules.ts";
import { drawState, enter, isState, routeSignedOut } from "./look-states.ts";
import { serveSignedIn, signIn, type SignedIn } from "./look-signed-in.ts";

/** The mock's tools on the host, whose fonts and libraries the browser needs, read-only. */
const TOOLS = "/home/ubuntu/.cache/itinerarywatch-mock/tools";

/** The headers `dist/_headers`' rule for every path gives, as a name to its value. */
function headersForEveryPath(text: string): Record<string, string> {
  const block = text.split(/\n(?=\S)/u).find((rule) => rule.startsWith("/*\n")) ?? "";
  const headers: Record<string, string> = {};
  for (const line of block.split("\n").slice(1)) {
    const { name, value } = /^\s*(?<name>[^:!]+):\s*(?<value>.*)$/u.exec(line)?.groups ?? {};
    if (name !== undefined && value !== undefined) {
      headers[name.trim().toLowerCase()] = value;
    }
  }
  return headers;
}

/** Run `step` on each of `items`, one after another: the pages share one browser. */
async function inTurn<T>(items: readonly T[], step: (item: T) => Promise<void>): Promise<void> {
  const [first, ...rest] = items;
  if (first !== undefined) {
    await step(first);
    await inTurn(rest, step);
  }
}

const { values } = parseArgs({
  options: {
    page: { type: "string" },
    plant: { type: "string" },
    session: { type: "string" },
    state: { type: "string" },
  },
});
const fault = values.plant ?? "";
if (fault !== "" && !(PLANTS as readonly string[]).includes(fault) && !RULE_PLANTS.has(fault)) {
  console.error(`--plant takes one of: ${[...PLANTS, ...RULE_PLANTS.keys()].join(", ")}.`);
  process.exit(2);
}
const sessionOf = (page: PageSpec): string => (page.signedIn ? "signed-in" : "signed-out");
const pages = PAGES.filter(
  (page) =>
    (values.page === undefined || page.path === values.page) &&
    (values.session === undefined || sessionOf(page) === values.session) &&
    (values.state === undefined || (isState(page) && page.state === values.state)),
);
if (pages.length === 0) {
  console.error(
    `--page takes one of: ${[...new Set(PAGES.map((page) => page.path))].join(", ")}; ` +
      "--session takes signed-in or signed-out; --state takes one of look-states.ts' states.",
  );
  process.exit(2);
}

const extra = headersForEveryPath(readFileSync("dist/_headers", "utf8"));
const server = await preview({
  configFile: false,
  logLevel: "silent",
  build: { outDir: "dist" },
  preview: { host: "127.0.0.1", port: 4317, strictPort: false },
});
const origin = new URL(server.resolvedUrls?.local[0] ?? "http://127.0.0.1:4317/").origin;
// The signed-in build and its server, only when a signed-in page is checked.
const signedIn: SignedIn | undefined = pages.some((page) => page.signedIn)
  ? await serveSignedIn()
  : undefined;
const browser = await chromium.launch({
  env: {
    ...process.env,
    FONTCONFIG_FILE: `${TOOLS}/fonts.conf`,
    LD_LIBRARY_PATH: `${TOOLS}/root/usr/lib/aarch64-linux-gnu`,
  },
});
const tally = { measured: 0, failed: 0, targets: 0 };
const bodies = new Map<string, number>();
const later = new Map<string, Set<string>>();

/**
 * A browser's page at `size` in `scheme`, whose requests are served as Cloudflare would; signed in
 * through the measuring tool's fakes if `session` (`signedIn`), or with every other origin answered
 * 503.
 */
async function pageAt(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  at: Browser,
  size: Size,
  scheme: "light" | "dark",
  session: boolean,
): Promise<Page> {
  const context = await at.newContext({
    viewport: { width: size.width, height: heightOf(size.width) },
    colorScheme: scheme,
    reducedMotion: "reduce",
    timezoneId: "America/New_York",
  });
  const page = await context.newPage();
  const cdp = await context.newCDPSession(page);
  // 200% text is the browser's default size doubled, as a reader sets it (WCAG 1.4.4).
  await cdp.send("Page.setFontSizes", { fontSizes: { standard: 16 * size.zoom } });
  if (session && signedIn !== undefined) {
    await signIn(cdp, signedIn);
    return page;
  }
  // Every response from the app gets `_headers`' headers; every other origin is answered 503.
  await routeSignedOut(context, origin, extra);
  return page;
}

/** Opens every fold. Runs in the page: self-contained. */
function openEveryFold(): void {
  for (const fold of document.querySelectorAll("details")) {
    fold.open = true;
  }
}

/**
 * Load `url` in `page`, wait for it to be drawn, and open every fold before it is measured, as the
 * mock's check opens them (E0.12-T03-S03): what a fold holds is measured too, and nothing hidden
 * in a closed one is measured as if it were shown.
 *
 * The tab's `sessionStorage` on `app` holds only `storage`, set before the page's own scripts run
 * (E0.12-T03-S05, D264): a page drawn while acting needs the acted user there, and every other
 * page needs it empty, since the pages of a session share a tab. The script runs on `app` alone,
 * and is removed once the page has loaded. A page in a state is loaded until its state is drawn
 * (`look-states.ts`), and each finding of that is returned.
 */
async function load(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  page: Page,
  url: string,
  spec: PageSpec,
  app: string,
): Promise<readonly string[]> {
  const storage = storageOf(spec);
  const cdp = await page.context().newCDPSession(page);
  // A script to evaluate on a new document runs only while the session's Page domain is enabled.
  await cdp.send("Page.enable");
  const source = `if (location.origin === ${JSON.stringify(app)}) {
    sessionStorage.clear();
    for (const [key, value] of Object.entries(${JSON.stringify(storage)})) {
      sessionStorage.setItem(key, value);
    }
  }`;
  const { identifier } = await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source });
  const startedAt = Date.now();
  await page.goto(url, { waitUntil: isState(spec) ? "load" : "networkidle" });
  await cdp.send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  await cdp.detach();
  const drawn = isState(spec) ? await drawState(page, spec, startedAt) : [];
  if (!isState(spec)) {
    await page.waitForSelector("h1");
    await page.waitForTimeout(300);
  }
  await page.evaluate(openEveryFold);
  // A fold opens in the stylesheet's 240ms (`--fold`), its content clipped until then
  // (E0.12-T03-S02): what it holds is measured once it is open.
  await page.waitForTimeout(300);
  return drawn;
}

/** Measure `spec` in `page`, at `size`, and print what it finds. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
async function check(page: Page, spec: PageSpec, size: Size, label: string): Promise<void> {
  const errors: string[] = [];
  const listen = (text: string): void => {
    if (text.includes("Content Security Policy")) {
      errors.push(`The Content Security Policy refused: ${text.slice(0, 110)}`);
    }
  };
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  page.on("console", (message) => {
    listen(message.text());
  });
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  page.on("pageerror", (error) => {
    errors.push(`The page threw: ${error.message.slice(0, 110)}`);
  });
  const base = spec.signedIn ? (signedIn?.origins.app ?? origin) : origin;
  enter(spec);
  const drawn = await load(page, `${base}${spec.path}`, spec, base);
  await page.evaluate(plantStyle, fault);
  await page.evaluate(plantMarkup, fault);
  const plantRule = RULE_PLANTS.get(fault);
  if (plantRule !== undefined) {
    await page.evaluate(plantRule);
  }
  const m = {
    ...(await page.evaluate(measureTexts)),
    ...(await page.evaluate(measureTargets)),
    ...(await page.evaluate(measureBroken)),
    ...(await page.evaluate(measureLayout)),
  };
  const ruled = await checkRules((inPage) => page.evaluate(inPage), spec, size);
  page.removeAllListeners("console");
  page.removeAllListeners("pageerror");
  const unanswered = signedIn?.problems.unanswered.splice(0) ?? [];
  const refused = unanswered.map((call) => `No fake answered ${call}`);
  const found = [...drawn, ...findings(m, spec, size), ...ruled, ...errors, ...refused];
  tally.measured += 1;
  tally.targets += m.targets.length;
  bodies.set(`${size.width}x${size.zoom}`, m.body);
  const name = `${spec.path}, ${sessionOf(spec)}${isState(spec) ? `, ${spec.state}` : ""}`;
  for (const line of uncounted(m, spec, m.root)) {
    // Light and dark draw the same boxes and words: each is listed once, by its size.
    later.set(name, (later.get(name) ?? new Set()).add(`${size.width} x${size.zoom}: ${line}`));
  }
  if (found.length > 0) {
    tally.failed += 1;
    console.log([`${label} ${name}`, ...found].join("\n  "));
  }
}

try {
  const runs: readonly { readonly scheme: "light" | "dark"; readonly size: Size }[] = (
    ["light", "dark"] as const
  ).flatMap((scheme) => SIZES.map((size) => ({ scheme, size })));
  const sessions = [false, true].filter((session) =>
    pages.some((page) => page.signedIn === session),
  );
  await inTurn(runs, ({ scheme, size }) =>
    inTurn(sessions, async (session) => {
      const page = await pageAt(browser, size, scheme, session);
      const label = `${scheme} ${size.width} x${size.zoom}`;
      const own = pages.filter((spec) => spec.signedIn === session);
      await inTurn(own, (spec) => check(page, spec, size, label));
      await page.context().close();
    }),
  );
} finally {
  await browser.close();
  await server.close();
  await signedIn?.close();
}
console.log(`Pages measured: ${tally.measured}, with ${tally.targets} links, buttons and fields.`);
console.log(`Body text, in px: ${JSON.stringify(Object.fromEntries(bodies))}.`);
for (const [name, lines] of later) {
  console.log(`Not counted until T03 rebuilds ${name} (D250): ${lines.size}`);
  console.log([...lines].map((line) => `  ${line}`).join("\n"));
}
if (tally.failed > 0) {
  console.log(`${tally.failed} of them had findings.`);
  process.exitCode = 1;
} else {
  console.log("No findings.");
}
