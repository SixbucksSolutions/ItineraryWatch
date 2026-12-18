// The look check (E0.12-T02-S02): the mock's `check.mjs` written again against the built app.
// RFC 2119 keywords; the capitals are load-bearing.
//
// Run on the agentspace host, from `web/`, after `npm run build`:
//
//   node scripts/look-check.ts [--page <path>] [--plant <fault>]
//
// It serves `dist/` with Vite's preview, on this machine alone, with the headers `dist/_headers`
// gives every response, the Content Security Policy among them, as Cloudflare would. It opens each
// page in Chromium at each of `look.ts`' sizes, light and dark, measures it (`look-measure.ts`), and
// prints every finding (`look.ts`' `findings`). It exits 1 on any finding, and 0 when there is none.
//
// - **It runs on the host only, never in CI** (the epic): v0.12 adds no browser to CI. The browser
//   is the host's Chromium headless shell, revision 1259, in `~/.cache/ms-playwright`, which
//   `playwright-core` 1.66.0 names; it is launched with the fonts and libraries the mock's tools
//   unpacked, read-only. No browser is downloaded into the repository.
// - **Every request to another origin is answered 503, with no body**, so nothing leaves the host.
//   Clerk's package, `@clerk/clerk-js` 6.50.1, then loads with no session, as when its Frontend API
//   is down, and each page is drawn signed out, "Sign in" included: the shell and today's signed-out
//   pages are what is checked. Refusing the request outright does the same after about 3 seconds of
//   Clerk's retries. The signed-in pages need Clerk and the API faked, which this does not do yet.
// - **`--plant <fault>` plants one fault of a kind in every page before it is measured**, so that a
//   pass is believed only once each kind has been seen to fail (`PLANTS`).
import { readFileSync } from "node:fs";
import process from "node:process";
import { parseArgs } from "node:util";

import { type Browser, chromium, type Page } from "playwright-core";
import { preview } from "vite";

import { findings, heightOf, type PageSpec, type Size, SIZES, uncounted } from "./look.ts";
import { measureBroken, measureLayout, measureTargets, measureTexts } from "./look-measure.ts";

/** The mock's tools on the host, whose fonts and libraries the browser needs, read-only. */
const TOOLS = "/home/ubuntu/.cache/itinerarywatch-mock/tools";

/** Each page checked, and whether T03 has rebuilt it in the design yet (`PageSpec`). */
const PAGES: readonly PageSpec[] = [
  { path: "/", rebuilt: false },
  { path: "/privacy", rebuilt: false },
  { path: "/settings", rebuilt: false },
  { path: "/watches/new", rebuilt: false },
  { path: "/watches/example", rebuilt: false },
  { path: "/sailings/0b7e7f2c-3f0a-4d4b-9c1e-2a5f6d7e8f90", rebuilt: false },
  { path: "/admin", rebuilt: false },
  { path: "/no-such-page", rebuilt: false },
];

/** The faults `--plant` can plant, each a kind the check MUST find, in the shell's own DOM. */
const PLANTS = [
  "contrast",
  "size",
  "body",
  "link",
  "control",
  "covered",
  "overflow",
  "broken",
  "capital",
  "h1",
  "edge",
  "skip",
  "csp",
] as const;

/** Plant `fault` if it is a change of style. Runs in the page: it MUST be self-contained. */
function plantStyle(fault: string): void {
  const link = document.querySelector<HTMLElement>("footer a");
  const style: Record<string, readonly [HTMLElement | null, string, string]> = {
    // #777777 is under 4.5:1 on the light page and on the dark one, so it fails as large text too.
    contrast: [link, "color", "#777777"],
    size: [link, "font-size", "16px"],
    body: [document.querySelector("main"), "font-size", "19px"],
    link: [link, "display", "inline"],
    edge: [document.querySelector(".brand"), "margin-left", "6px"],
    skip: [document.querySelector(".skip"), "top", "-10rem"],
  };
  const [element, name, value] = style[fault] ?? [null, "", ""];
  element?.style.setProperty(name, value, "important");
}

/** Plant `fault` if it is something added to the shell. Runs in the page: self-contained. */
function plantMarkup(fault: string): void {
  const footer = document.querySelector("footer");
  const link = footer?.querySelector("a")?.getBoundingClientRect();
  const markup: Record<string, string> = {
    control: '<button type="button">Planted</button>',
    covered: "<div>Planted</div>",
    overflow: "<div>Planted</div>",
    broken: "<div>Disembarkation</div>",
    capital: "<p>planted, a line in lower case</p>",
    h1: "<h1>A second heading</h1>",
    // A style attribute, which the Content Security Policy MUST refuse.
    csp: '<p style="color: red">Planted inline style</p>',
  };
  footer?.insertAdjacentHTML("beforeend", markup[fault] ?? "");
  const added = footer?.lastElementChild;
  if (!(added instanceof HTMLElement) || markup[fault] === undefined) {
    return;
  }
  if (fault === "control") {
    added.style.minHeight = "40px";
  } else if (fault === "covered" && link !== undefined) {
    Object.assign(added.style, {
      position: "absolute",
      left: `${link.left + scrollX}px`,
      top: `${link.top + scrollY}px`,
      width: "10px",
      height: `${link.height}px`,
    });
  } else if (fault === "overflow") {
    added.style.width = "150vw";
  } else if (fault === "broken") {
    added.style.width = "4em";
  }
}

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

const { values } = parseArgs({ options: { page: { type: "string" }, plant: { type: "string" } } });
const fault = values.plant ?? "";
if (fault !== "" && !(PLANTS as readonly string[]).includes(fault)) {
  console.error(`--plant takes one of: ${PLANTS.join(", ")}.`);
  process.exit(2);
}
const pages = PAGES.filter((page) => values.page === undefined || page.path === values.page);
if (pages.length === 0) {
  console.error(`--page takes one of: ${PAGES.map((page) => page.path).join(", ")}.`);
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

/** A browser's page at `size` in `scheme`, whose requests are served as Cloudflare would. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
async function pageAt(at: Browser, size: Size, scheme: "light" | "dark"): Promise<Page> {
  const context = await at.newContext({
    viewport: { width: size.width, height: heightOf(size.width) },
    colorScheme: scheme,
    reducedMotion: "reduce",
    timezoneId: "America/New_York",
  });
  // Every response from the app gets `_headers`' headers; every other origin is answered 503.
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- Playwright's own type.
  await context.route("**/*", async (route) => {
    if (route.request().url().startsWith(`${origin}/`)) {
      const response = await route.fetch();
      await route.fulfill({ response, headers: { ...response.headers(), ...extra } });
    } else {
      await route.fulfill({ status: 503, body: "" });
    }
  });
  const page = await context.newPage();
  // 200% text is the browser's default size doubled, as a reader sets it (WCAG 1.4.4).
  const cdp = await context.newCDPSession(page);
  await cdp.send("Page.setFontSizes", { fontSizes: { standard: 16 * size.zoom } });
  return page;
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
  await page.goto(`${origin}${spec.path}`, { waitUntil: "networkidle" });
  await page.waitForSelector("h1");
  await page.waitForTimeout(300);
  await page.evaluate(plantStyle, fault);
  await page.evaluate(plantMarkup, fault);
  const m = {
    ...(await page.evaluate(measureTexts)),
    ...(await page.evaluate(measureTargets)),
    ...(await page.evaluate(measureBroken)),
    ...(await page.evaluate(measureLayout)),
  };
  page.removeAllListeners("console");
  page.removeAllListeners("pageerror");
  const found = [...findings(m, spec, size), ...errors];
  tally.measured += 1;
  tally.targets += m.targets.length;
  bodies.set(`${size.width}x${size.zoom}`, m.body);
  for (const line of uncounted(m, spec, m.root)) {
    later.set(spec.path, (later.get(spec.path) ?? new Set()).add(line));
  }
  if (found.length > 0) {
    tally.failed += 1;
    console.log([`${label} ${spec.path}`, ...found].join("\n  "));
  }
}

try {
  const runs: readonly { readonly scheme: "light" | "dark"; readonly size: Size }[] = (
    ["light", "dark"] as const
  ).flatMap((scheme) => SIZES.map((size) => ({ scheme, size })));
  await inTurn(runs, async ({ scheme, size }) => {
    const page = await pageAt(browser, size, scheme);
    await inTurn(pages, (spec) => check(page, spec, size, `${scheme} ${size.width} x${size.zoom}`));
    await page.context().close();
  });
} finally {
  await browser.close();
  await server.close();
}
console.log(`Pages measured: ${tally.measured}, with ${tally.targets} links, buttons and fields.`);
console.log(`Body text, in px: ${JSON.stringify(Object.fromEntries(bodies))}.`);
for (const [path, lines] of later) {
  console.log(`Not counted until T03 rebuilds ${path}: ${lines.size} kinds, such as`);
  console.log(
    [...lines]
      .slice(0, 3)
      .map((line) => `  ${line}`)
      .join("\n"),
  );
}
if (tally.failed > 0) {
  console.log(`${tally.failed} of them had findings.`);
  process.exitCode = 1;
} else {
  console.log("No findings.");
}
