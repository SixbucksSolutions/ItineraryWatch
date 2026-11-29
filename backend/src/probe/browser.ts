/**
 * The live page loader for the Browser Rendering probes (E0.1-T03-S01, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * It loads one line's search page through the Worker's `BROWSER` binding with
 * `@cloudflare/puppeteer`, and keeps what the page fetched that the line's reader needs. It judges
 * nothing: the line's reader does (backend/src/probe/celebrity-browser.ts and norwegian-browser.ts).
 *
 * - A run MUST load the page once: one `goto` of the search URL, with no reload, no retry, no click
 *   and no scrolling to load more. It MUST NOT call `fetch` itself.
 * - It MUST NOT disguise the browser, which is Terry's open decision: no `setUserAgent`, no
 *   `setExtraHTTPHeaders`, no `evaluateOnNewDocument`, no stealth plugin, and nothing that changes
 *   `navigator.webdriver` or another fingerprint. Only the viewport is set, to an ordinary size.
 * - It SHOULD NOT intercept or abort the page's own requests, and does not: it only listens.
 * - It MUST close the browser in a `finally`, and MUST NOT throw: a failure is in `error`.
 * - It MUST NOT log or keep a cookie, any header but `x-nclh-country`, `location`, and the two cache
 *   facts of a response's HTTP facts (`cf-cache-status` and `age`), or a body
 *   the plan does not watch. A redirect's body cannot be read, so a captured 3xx has a null body.
 */

import type { Browser, BrowserWorker, HTTPResponse, Page } from "@cloudflare/puppeteer";
import puppeteer from "@cloudflare/puppeteer";
import type { HttpFacts } from "./report";
import { NO_RESPONSE } from "./report";

/** One response the page itself fetched, kept because the line's plan watches its URL. */
export interface CapturedResponse {
  readonly url: string;
  readonly method: string;
  /** The request's body, such as a GraphQL POST's JSON; null when it had none. */
  readonly requestBody: string | null;
  readonly http: HttpFacts;
  /**
   * Only these response headers, lower-cased, when present: `x-nclh-country`, and `location`, which
   * a reader reports only as its scheme, host and path. Never a cookie.
   */
  readonly headers: Readonly<Record<string, string>>;
  /** The response body as text, at most 2,000,000 characters; null when it could not be read. */
  readonly body: string | null;
}

/** What one page load through Browser Rendering saw. */
export interface PageLoad {
  /** The URL the browser was sent to. */
  readonly url: string;
  readonly finalUrl: string | null;
  /** The top-level document's HTTP facts; NO_RESPONSE when none came back. */
  readonly document: HttpFacts;
  readonly title: string | null;
  /** The page's visible text, including open shadow roots, at most 20,000 characters. */
  readonly text: string;
  /** Watched responses, in the order they arrived. */
  readonly captured: readonly CapturedResponse[];
  readonly webdriver: boolean | null;
  readonly userAgent: string | null;
  /** Set when the load did not finish cleanly. */
  readonly error: {
    readonly stage: "launch" | "navigate" | "wait";
    readonly message: string;
  } | null;
}

/** How to load one line's page. */
export interface PagePlan {
  readonly url: string;
  /** True for a response the reader needs, such as the search API. */
  readonly watch: (url: string, method: string, requestBody: string | null) => boolean;
}

/** The response headers a capture keeps. Any other header, and every cookie, MUST be dropped. */
const KEPT_HEADERS = ["x-nclh-country", "location"] as const;

/** The longest captured body kept, in characters. */
export const MAX_BODY_CHARS = 2_000_000;

/** The longest page text kept, in characters. */
export const MAX_TEXT_CHARS = 20_000;

/** How long the one navigation MAY take. */
const NAVIGATION_TIMEOUT_MS = 30_000;

/**
 * How long the loader waits for a watched response, settle included, counted from the start of the
 * navigation, so that a slow navigation does not lengthen the run.
 */
const WAIT_LIMIT_MS = 35_000;

/** How long launching the browser MAY take before the load is a `launch` failure. */
const LAUNCH_TIMEOUT_MS = 15_000;

/**
 * How long any other single step of the browser's MAY take: opening the page, setting its viewport,
 * reading its title, text and navigator, and closing it. Without this, a stalled step would wait out
 * puppeteer's own protocol timeout, far past the proof run's 120-second limit on the whole route.
 */
const STEP_TIMEOUT_MS = 5_000;

/** How long the loader waits after the first watched response, for the page's next calls. */
const SETTLE_MS = 5_000;

/** How long the loader waits for watched bodies still being read once the wait is over. */
const BODY_GRACE_MS = 5_000;

/** An ordinary desktop viewport. Setting it does not disguise the browser. */
const VIEWPORT = { width: 1366, height: 900 } as const;

/** The longest error message kept, in characters. */
const MAX_MESSAGE_CHARS = 300;

/**
 * Collects the page's text, walking into open shadow roots, which `innerText` does not reach. It is
 * a string so that it runs in the page without DOM types in the Worker's build.
 */
const PAGE_TEXT_SCRIPT = `(() => {
  const skip = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE"]);
  const parts = [];
  let length = 0;
  const walk = (node) => {
    if (length > ${String(MAX_TEXT_CHARS)}) return;
    if (node.nodeType === 3) {
      const text = (node.textContent || "").replace(/\\s+/g, " ").trim();
      if (text !== "") { parts.push(text); length += text.length + 1; }
      return;
    }
    if (node.nodeType === 1 && skip.has(node.tagName)) return;
    if (node.shadowRoot) walk(node.shadowRoot);
    for (const child of node.childNodes) walk(child);
  };
  if (document.body) walk(document.body);
  return parts.join(" ").slice(0, ${String(MAX_TEXT_CHARS)});
})()`;

/** A capture while it is being filled in: its arrival order and its body, read later. */
interface PendingCapture {
  readonly order: number;
  readonly url: string;
  readonly method: string;
  readonly requestBody: string | null;
  readonly http: HttpFacts;
  readonly headers: Readonly<Record<string, string>>;
  body: string | null;
  bodyRead: Promise<void>;
}

function errorMessage(error: unknown): string {
  const message = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
  const oneLine = message.replaceAll(/\s+/gu, " ").trim();
  return oneLine.length > MAX_MESSAGE_CHARS ? `${oneLine.slice(0, MAX_MESSAGE_CHARS)}…` : oneLine;
}

function facts(response: HTTPResponse): HttpFacts {
  const headers = response.headers();
  return {
    status: response.status(),
    server: headers.server ?? null,
    contentType: headers["content-type"] ?? null,
    cacheStatus: headers["cf-cache-status"] ?? null,
    age: headers.age ?? null,
  };
}

function keptHeaders(response: HTTPResponse): Record<string, string> {
  const all = response.headers();
  const kept: Record<string, string> = {};
  for (const name of KEPT_HEADERS) {
    const value = all[name];
    if (value !== undefined) {
      kept[name] = value;
    }
  }
  return kept;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

/** `step`, rejected when it has not settled within `ms`. */
function within<T>(ms: number, what: string, step: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => {
      reject(new Error(`${what} took longer than ${String(ms / 1000)} seconds.`));
    }, ms);
  });
  return Promise.race([step, timeout]).finally(() => {
    clearTimeout(timer);
  });
}

/** Runs `step`, answering null instead of throwing. */
async function orNull<T>(step: () => Promise<T>): Promise<T | null> {
  try {
    return await step();
  } catch {
    return null;
  }
}

/** Watches the page's responses, keeping those the plan watches, without changing any request. */
class ResponseWatcher {
  private readonly pending: PendingCapture[] = [];
  private arrivals = 0;
  private document: HttpFacts = NO_RESPONSE;
  private firstWatched: (() => void) | null = null;
  /** Resolves when the first watched response has arrived. */
  readonly watchedArrived: Promise<void>;

  constructor(
    private readonly page: Page,
    private readonly plan: PagePlan,
  ) {
    this.watchedArrived = new Promise((resolve) => {
      this.firstWatched = resolve;
    });
    page.on("response", (response) => {
      void this.onResponse(response);
    });
  }

  /** The top-level document's facts, as last seen on the main frame. */
  get documentFacts(): HttpFacts {
    return this.document;
  }

  private async onResponse(response: HTTPResponse): Promise<void> {
    // The order is taken before anything is awaited, so captures keep their arrival order.
    const order = this.arrivals++;
    try {
      const request = response.request();
      if (request.isNavigationRequest() && request.frame() === this.page.mainFrame()) {
        this.document = facts(response);
      }
      const url = response.url();
      const method = request.method();
      const requestBody = request.hasPostData()
        ? ((await orNull(() => request.fetchPostData())) ?? null)
        : null;
      if (!this.plan.watch(url, method, requestBody)) {
        return;
      }
      const capture: PendingCapture = {
        order,
        url,
        method,
        requestBody,
        http: facts(response),
        headers: keptHeaders(response),
        body: null,
        bodyRead: Promise.resolve(),
      };
      capture.bodyRead = (async () => {
        const text = await orNull(() => response.text());
        capture.body = text === null ? null : text.slice(0, MAX_BODY_CHARS);
      })();
      this.pending.push(capture);
      this.firstWatched?.();
    } catch {
      // A response the watcher cannot read is left out; the reader then says what is missing.
    }
  }

  /** Waits up to `ms` for the bodies still being read. */
  async bodies(ms: number): Promise<void> {
    await Promise.race([Promise.allSettled(this.pending.map((c) => c.bodyRead)), sleep(ms)]);
  }

  /** The captures in arrival order, as they stand now. */
  captured(): CapturedResponse[] {
    return [...this.pending]
      .toSorted((a, b) => a.order - b.order)
      .map(({ url, method, requestBody, http, headers, body }) => ({
        url,
        method,
        requestBody,
        http,
        headers,
        body,
      }));
  }
}

/** Waits for a watched response and a settle after it, or the wait's limit, whichever is first. */
async function waitForWatched(watcher: ResponseWatcher, startedAt: number): Promise<boolean> {
  const limit = sleep(Math.max(0, startedAt + WAIT_LIMIT_MS - Date.now())).then(() => false);
  const arrived = watcher.watchedArrived.then(() => true);
  if (!(await Promise.race([arrived, limit]))) {
    return false;
  }
  await Promise.race([sleep(SETTLE_MS), limit]);
  return true;
}

async function loadOnce(binding: BrowserWorker, plan: PagePlan): Promise<PageLoad> {
  let browser: Browser;
  let page: Page;
  // oxlint-disable-next-line import/no-named-as-default-member -- The default export is the documented entry; the named `launch` is the same method taken off its instance.
  const launching = puppeteer.launch(binding);
  try {
    browser = await within(LAUNCH_TIMEOUT_MS, "Launching the browser", launching);
  } catch (error) {
    // A browser that launches after the time is up MUST still be closed.
    void launching.then((late) => orNull(() => late.close())).catch(() => {});
    return launchFailure(plan, error);
  }

  try {
    try {
      page = await within(STEP_TIMEOUT_MS, "Opening a page", browser.newPage());
      await within(STEP_TIMEOUT_MS, "Setting the viewport", page.setViewport(VIEWPORT));
    } catch (error) {
      return launchFailure(plan, error);
    }

    const watcher = new ResponseWatcher(page, plan);
    let error: PageLoad["error"] = null;
    let document: HttpFacts = NO_RESPONSE;

    const startedAt = Date.now();
    try {
      const response = await page.goto(plan.url, {
        timeout: NAVIGATION_TIMEOUT_MS,
        waitUntil: "domcontentloaded",
      });
      document = response === null ? watcher.documentFacts : facts(response);
    } catch (navigationError) {
      document = watcher.documentFacts;
      error = { stage: "navigate", message: errorMessage(navigationError) };
    }

    if (error === null || document.status !== null) {
      const watched = await waitForWatched(watcher, startedAt);
      if (!watched && error === null) {
        error = {
          stage: "wait",
          message: `No watched response arrived within ${String(WAIT_LIMIT_MS / 1000)} seconds of the navigation's start.`,
        };
      }
      await watcher.bodies(BODY_GRACE_MS);
    }

    const [title, text, webdriver, userAgent] = await Promise.all([
      orNull(() => within(STEP_TIMEOUT_MS, "Reading the title", page.title())),
      orNull(() => within(STEP_TIMEOUT_MS, "Reading the text", page.evaluate(PAGE_TEXT_SCRIPT))),
      orNull(() =>
        within(STEP_TIMEOUT_MS, "Reading navigator", page.evaluate("navigator.webdriver")),
      ),
      orNull(() =>
        within(STEP_TIMEOUT_MS, "Reading navigator", page.evaluate("navigator.userAgent")),
      ),
    ]);

    return {
      url: plan.url,
      finalUrl: document.status === null && error !== null ? null : page.url(),
      document,
      title: typeof title === "string" && title !== "" ? title : null,
      text: typeof text === "string" ? text.slice(0, MAX_TEXT_CHARS) : "",
      captured: watcher.captured(),
      webdriver: typeof webdriver === "boolean" ? webdriver : null,
      userAgent: typeof userAgent === "string" ? userAgent : null,
      error,
    };
  } finally {
    await orNull(() => within(STEP_TIMEOUT_MS, "Closing the browser", browser.close()));
  }
}

function launchFailure(plan: PagePlan, error: unknown): PageLoad {
  return {
    url: plan.url,
    finalUrl: null,
    document: NO_RESPONSE,
    title: null,
    text: "",
    captured: [],
    webdriver: null,
    userAgent: null,
    error: { stage: "launch", message: errorMessage(error) },
  };
}

/**
 * Loads one page through the binding, once. Never throws: a failure is in `error`.
 *
 * The binding is typed as `@cloudflare/puppeteer`'s `BrowserWorker`, which both the Worker's
 * `BrowserRun` binding and a plain `Fetcher` satisfy.
 */
export function browserPageLoader(binding: BrowserWorker): (plan: PagePlan) => Promise<PageLoad> {
  return async (plan) => {
    try {
      return await loadOnce(binding, plan);
    } catch (error) {
      // Nothing above SHOULD throw; anything that does is the browser's failure, reported as one.
      return launchFailure(plan, error);
    }
  };
}
