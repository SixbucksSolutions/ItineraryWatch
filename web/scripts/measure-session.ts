// One whole measurement: the browser, the runs, and the results file (E0.12-T02-S01, D246). RFC
// 2119 keywords; the capitals are load-bearing.
//
// - **The browser is the host's Chromium**, the headless shell Playwright 1.66.0 installed under
//   `~/.cache/ms-playwright`, launched with the environment the mock's `tools/run.sh` sets
//   (`FONTCONFIG_FILE` and `LD_LIBRARY_PATH`, read from the folder it names, never changed). **No
//   browser is downloaded, kept in the repository or run in CI.**
// - **Each run walks every trail at every width**, one browser context a trail, so that a cell's
//   runs are spread over the whole measurement and a slow minute does not fall on one cell.
// - **The local build is made in a folder of its own and removed by its exact path** (D227).
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";

import { type Browser, chromium } from "playwright-core";
import playwright from "playwright-core/package.json" with { type: "json" };

import { buildLocal } from "./measure-build.ts";
import type { Problems } from "./measure-intercept.ts";
import { liveOrigins } from "./measure-origins.ts";
import {
  onlyPages,
  type PageId,
  signedInTrails,
  signedOutTrails,
  type Trail,
  VIEWPORTS,
} from "./measure-plan.ts";
import type { Recorded } from "./measure-report.ts";
import { runTrail, type Sample, type Target } from "./measure-run.ts";
import { serveDist } from "./measure-server.ts";
import { THROTTLE, type Throttle } from "./measure-throttle.ts";

/** What a results file says about its measurement. */
export interface Meta {
  readonly kind: "local" | "live";
  /** The live origin, or `local build`. */
  readonly origin: string;
  readonly commit: string;
  /** Whether tracked files had uncommitted changes. */
  readonly dirty: boolean;
  readonly startedAt: string;
  readonly finishedAt: string;
  readonly runs: number;
  readonly chromium: string;
  readonly playwrightCore: string;
  readonly node: string;
  readonly throttle: Throttle;
}

/** A results file. */
export interface Results {
  readonly meta: Meta;
  readonly samples: readonly Recorded[];
}

/** What `local` and `live` are told. */
export interface Options {
  readonly runs: number;
  readonly widths: readonly number[];
  /** The mock's tools folder, which holds the Chromium's fonts and libraries on the host. */
  readonly tools: string;
  /** Where the results file is written. */
  readonly out: string;
  /** The pages measured, or every page when empty (`onlyPages`). */
  readonly pages: readonly PageId[];
}

/** The folder of the mock's tools on the agentspace host. */
export const DEFAULT_TOOLS = "/home/ubuntu/.cache/itinerarywatch-mock/tools";

const WEB_ROOT = join(import.meta.dirname, "..");
const REPO_ROOT = join(WEB_ROOT, "..");

const log = (line: string): void => {
  process.stderr.write(`${line}\n`);
};

/** Launch the host's Chromium with the environment `run.sh` sets, read from `tools`. */
function launch(tools: string): Promise<Browser> {
  return chromium.launch({
    env: {
      ...process.env,
      FONTCONFIG_FILE: join(tools, "fonts.conf"),
      LD_LIBRARY_PATH: join(tools, "root", "usr", "lib", "aarch64-linux-gnu"),
    },
  });
}

function git(...args: readonly string[]): string {
  const result = spawnSync("git", ["-C", REPO_ROOT, ...args], { encoding: "utf8" });
  return result.status === 0 ? result.stdout.trim() : "unknown";
}

function verify(sample: Readonly<Sample>, target: Readonly<Target>): void {
  if (target.faked && !sample.calls.includes("POST /login")) {
    throw new Error(`The ${sample.page} page did not sign in: it made no POST /login.`);
  }
}

async function oneRun(
  browser: Browser,
  target: Target,
  trails: readonly Trail[],
  widths: readonly number[],
  problems: Problems,
): Promise<readonly Sample[]> {
  const found: Sample[] = [];
  for (const viewport of VIEWPORTS.filter(({ width }) => widths.includes(width))) {
    for (const trail of trails) {
      found.push(...(await runTrail(browser, target, trail, viewport, problems)));
      if (problems.unanswered.length > 0) {
        const unanswered = [...new Set(problems.unanswered)].join(", ");
        throw new Error(`A request no fake answered, or the live guard refused: ${unanswered}.`);
      }
    }
    log(`  ${String(viewport.width)}px done`);
  }
  return found;
}

/**
 * Run `options.runs` runs of `trails` at each width against `target`. **Any request no fake
 * answered, any step that fails and any signed-in load with no `POST /login` stops the
 * measurement**, since a table of pages that never signed in would be a wrong one.
 */
async function measure(
  kind: Meta["kind"],
  origin: string,
  target: Target,
  options: Options,
): Promise<void> {
  const startedAt = new Date().toISOString();
  const browser = await launch(options.tools);
  try {
    const all = kind === "local" ? signedInTrails() : signedOutTrails();
    const trails = options.pages.length === 0 ? all : onlyPages(all, options.pages);
    const problems: Problems = { unanswered: [] };
    const samples: Recorded[] = [];
    for (let run = 1; run <= options.runs; run += 1) {
      log(`run ${String(run)} of ${String(options.runs)}`);
      for (const sample of await oneRun(browser, target, trails, options.widths, problems)) {
        verify(sample, target);
        samples.push({ ...sample, run });
      }
    }
    const meta: Meta = {
      kind,
      origin,
      commit: git("rev-parse", "HEAD"),
      dirty: git("status", "--porcelain", "--untracked-files=no") !== "",
      startedAt,
      finishedAt: new Date().toISOString(),
      runs: options.runs,
      chromium: browser.version(),
      playwrightCore: playwright.version,
      node: process.version,
      throttle: THROTTLE,
    };
    await writeFile(options.out, `${JSON.stringify({ meta, samples } satisfies Results)}\n`);
    log(`Wrote ${String(samples.length)} samples to ${options.out}.`);
  } finally {
    await browser.close();
  }
}

/** Build the web app with the example instance's values, serve it, fake the API and Clerk, measure. */
export async function measureLocal(options: Options): Promise<void> {
  const scratch = await mkdtemp(join(tmpdir(), "itinerarywatch-measure-"));
  try {
    const example = await readFile(join(REPO_ROOT, "instance.example.json"), "utf8");
    await buildLocal(WEB_ROOT, example, join(scratch, "dist"));
    const served = await serveDist(join(scratch, "dist"));
    try {
      const origins = {
        app: served.origin,
        api: "https://api.example.com",
        clerk: "https://clerk.example.com",
      };
      await measure("local", "local build", { origins, faked: true }, options);
    } finally {
      await served.close();
    }
  } finally {
    // Only the folder this run made, by its exact path.
    await rm(scratch, { recursive: true, force: true });
  }
}

/** Measure the signed-out pages of the live site at `origin`, which are only read. */
export async function measureLive(origin: string, options: Options): Promise<void> {
  const app = new URL(origin).origin;
  const { api, clerk } = await liveOrigins(app);
  await measure("live", app, { origins: { app, api, clerk }, faked: false }, options);
}
