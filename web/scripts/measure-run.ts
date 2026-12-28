// Runs one `Trail` in one browser context and returns each step's numbers (E0.12-T02-S01, D246).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **Cold** is a new browser context with an empty cache; **warm** is a page reached by clicking a
//   link in the same context.
// - **Throttling is applied through the Chrome DevTools Protocol on every run, cold and warm**
//   (`measure-throttle.ts`): `Network.emulateNetworkConditions` and
//   `Emulation.setCPUThrottlingRate`.
// - **The fakes** answer the API's and Clerk's origins through the Fetch domain, **each held back
//   by the throttle's latency and its bytes' time**, since the emulation does not reach a request
//   the Fetch domain fulfils. A preflight is one of the requests the Fetch domain sees, so it is
//   answered, and held back, like the rest. **A request to either origin that no fake answers
//   fails the run.**
// - **On the live site nothing is faked**: the Fetch domain only guards the API's origin and
//   Clerk's, continuing a `GET` to Clerk's and failing anything else.
// - **The fonts Chrome drew the page's text in are read from its first paint until it is read**
//   (`measure-font-reader.ts`, E0.12-T04-S02), so that a swap is seen.
import type { Browser, Page } from "playwright-core";

import { FontReader } from "./measure-font-reader.ts";
import { type FontReading, type PlatformFonts, platformFontsOf } from "./measure-fonts.ts";
import { intercept, type Problems } from "./measure-intercept.ts";
import { type ByOrigin, type Origins, settle, totals, Tracker } from "./measure-network.ts";
import {
  installRecorder,
  PREVIOUS_KEY,
  READ_EXPRESSION,
  type Reading,
  STOP_EXPRESSION,
} from "./measure-page.ts";
import { isInjected, linkTo, type PageId, PATHS, type Step, type Trail } from "./measure-plan.ts";
import { analyze, brief, type FontChange, type Replaced } from "./measure-text.ts";
import { networkConditions, THROTTLE } from "./measure-throttle.ts";

/** What a run measures against. */
export interface Target {
  readonly origins: Origins;
  /** Whether the API's and Clerk's origins are faked; if not, they are guarded. */
  readonly faked: boolean;
}

/** One step's numbers: one sample of one cell. */
export interface Sample {
  readonly page: PageId;
  readonly width: number;
  readonly mode: "cold" | "warm";
  /** Largest Contentful Paint, in milliseconds from the navigation's start. */
  readonly lcpMs: number | null;
  readonly fcpMs: number | null;
  /** When the page's drawn text last changed, in milliseconds from the navigation's start. */
  readonly lastTextMs: number | null;
  /** Cumulative Layout Shift when the page had settled. */
  readonly clsLoad: number;
  /** Cumulative Layout Shift from the load until the page was left by a click. */
  readonly clsLeave: number | null;
  /** The elements that shifted, by tag and class, and each shift's value. */
  readonly shifts: readonly {
    readonly value: number;
    readonly t: number;
    readonly sources: readonly string[];
  }[];
  readonly replaced: readonly {
    readonly before: string;
    readonly after: string | null;
    readonly t: number;
  }[];
  readonly fontChanges: readonly FontChange[];
  /** The families of the web fonts that loaded, if any. */
  readonly webFonts: readonly string[];
  /**
   * The fonts Chrome drew the page's text in, at its first paint and at rest, and its swaps
   * (`measure-fonts.ts`). **Absent in a results file older than E0.12-T04-S02**, which did not
   * read them.
   */
  readonly platformFonts?: PlatformFonts;
  readonly bytes: ByOrigin;
  readonly requests: ByOrigin;
  /** The calls to the API's origin, as `METHOD path`, a preflight included. */
  readonly calls: readonly string[];
  /** The page's console errors, if any, cut short. */
  readonly errors: readonly string[];
}

/** Opens a page in a new context, throttled, recorded and intercepted. */
async function openPage(
  browser: Browser,
  target: Target,
  viewport: { readonly width: number; readonly height: number },
  problems: Problems,
): Promise<{ page: Page; tracker: Tracker; fonts: FontReader; errors: string[] }> {
  const context = await browser.newContext({ viewport, deviceScaleFactor: 1 });
  const page = await context.newPage();
  const cdp = await context.newCDPSession(page);
  await cdp.send("Network.enable");
  await cdp.send("Network.emulateNetworkConditions", networkConditions(THROTTLE));
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: THROTTLE.cpuSlowdownMultiplier });
  await intercept(cdp, target.origins, target.faked, THROTTLE, problems);
  const tracker = new Tracker(target.origins);
  tracker.attach(cdp);
  const fonts = await FontReader.attach(cdp);
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") {
      errors.push(brief(message.text(), 120));
    }
  });
  page.on("pageerror", (error) => {
    errors.push(brief(error.message, 120));
  });
  await page.addInitScript(installRecorder, PREVIOUS_KEY);
  return { page, tracker, fonts, errors };
}

/** Clicks the link a step leaves by, adding it first when no page has it. */
async function leave(page: Page, step: Step): Promise<void> {
  if (isInjected(step.leaveTo)) {
    await page.evaluate((href) => {
      const link = document.createElement("a");
      link.href = href;
      link.textContent = "A link to no page";
      document.body.append(link);
    }, step.leaveTo);
  }
  const link = page.locator(linkTo(step.leaveTo)).first();
  if ((await link.count()) === 0) {
    throw new Error(`The page ${page.url()} has no link to ${step.leaveTo}.`);
  }
  await link.click();
  await page.waitForURL((url) => url.pathname === step.leaveTo, { waitUntil: "load" });
}

function sampleOf(
  step: Step,
  index: number,
  width: number,
  reading: Reading,
  fontReadings: readonly FontReading[],
  tracker: Tracker,
  errors: readonly string[],
): Sample {
  const { bytes, requests } = totals(tracker, tracker.epoch);
  const report = analyze(reading.frames);
  const counted = reading.shifts.filter(({ input }) => !input);
  return {
    page: step.page,
    width,
    mode: index === 0 ? "cold" : "warm",
    lcpMs: reading.lcp?.t ?? null,
    fcpMs: reading.fcp,
    lastTextMs: reading.frames.at(-1)?.t ?? null,
    clsLoad: counted.reduce((sum, { value }) => sum + value, 0),
    clsLeave: null,
    shifts: counted.map(({ value, t, sources }) => ({ value, t, sources })),
    replaced: report.replaced.map((r: Replaced) => ({
      ...r,
      before: brief(r.before),
      after: r.after === null ? null : brief(r.after),
    })),
    fontChanges: report.fontChanges,
    webFonts: reading.fonts,
    platformFonts: platformFontsOf(fontReadings, reading.fcp),
    bytes,
    requests,
    calls: tracker
      .requestsOf(tracker.epoch)
      .filter(({ origin }) => origin === "api")
      .map(({ call }) => call),
    errors: [...errors],
  };
}

/**
 * Run `trail` at `viewport`: load its first page, and for each step wait until the network is
 * quiet and one second more, read the page, stop its recorder and click to the next. **A page's
 * "through leaving" shift is read by the page after it**, whose recorder is told how the last one
 * ended; the page the last step leaves for is loaded for that and not measured.
 */
export async function runTrail(
  browser: Browser,
  target: Target,
  trail: Trail,
  viewport: { readonly width: number; readonly height: number },
  problems: Problems,
): Promise<readonly Sample[]> {
  const { page, tracker, fonts, errors } = await openPage(browser, target, viewport, problems);
  const done: { sample: Sample; record: boolean }[] = [];
  const left = (reading: Reading): void => {
    const last = done.at(-1);
    if (last !== undefined) {
      last.sample = { ...last.sample, clsLeave: reading.previous?.shift ?? null };
    }
  };
  try {
    const first = trail.steps[0];
    if (first === undefined) {
      throw new Error("A trail has no step.");
    }
    await page.goto(`${target.origins.app}${PATHS[first.page]}`, { waitUntil: "load" });
    for (const [index, step] of trail.steps.entries()) {
      await settle(tracker);
      const fontReadings = await fonts.atRest();
      const reading = await page.evaluate<Reading>(READ_EXPRESSION);
      await page.evaluate(STOP_EXPRESSION);
      left(reading);
      done.push({
        sample: sampleOf(step, index, viewport.width, reading, fontReadings, tracker, errors),
        record: step.record,
      });
      errors.length = 0;
      await leave(page, step);
    }
    left(await page.evaluate<Reading>(READ_EXPRESSION));
    return done.filter(({ record }) => record).map(({ sample }) => sample);
  } finally {
    await page.context().close();
  }
}
