// Measures how the web app loads: Largest Contentful Paint, layout shift, text drawn and then
// replaced, the fonts Chrome drew the text in and their swaps (E0.12-T04-S02), and bytes loaded,
// for each page at 390, 1280 and 2560 pixels wide, cold and warm (E0.12-T02-S01, D246). RFC 2119
// keywords; the capitals are load-bearing. `web/README.md` says how to run it, and
// `docs/runs/v0.12-beautification.md` holds its method and the baseline.
//
//   node scripts/measure.ts local --out <file> [--runs 5] [--widths 390,1280,2560] [--pages new,change] [--tools <dir>]
//   node scripts/measure.ts live <origin> --out <file> [--runs 5] [--widths ...] [--tools <dir>]
//   node scripts/measure.ts table <file>
//   node scripts/measure.ts compare <first file> <second file>
//
// `local` builds the web app with `instance.example.json`'s values and a `pk_live_` key derived from
// its Frontend API, serves it as the Worker would, and fakes the API and Clerk. `live` measures the
// signed-out pages of the live site, which it only reads. Both throttle every run
// (`measure-throttle.ts`). The helper modules are in this folder, `measure-*.ts`, and their tests
// are run by `npm run test`.
import { readFile } from "node:fs/promises";
import process from "node:process";
import { parseArgs } from "node:util";

import { isPageId, PATHS, VIEWPORTS } from "./measure-plan.ts";
import { cellsOf, compareRuns, evaluateTargets, tableMarkdown } from "./measure-report.ts";
import { fontTableMarkdown } from "./measure-report-fonts.ts";
import {
  DEFAULT_TOOLS,
  measureLive,
  measureLocal,
  type Options,
  type Results,
} from "./measure-session.ts";

const USAGE = `Usage:
  node scripts/measure.ts local --out <file> [--runs 5] [--widths 390,1280,2560] [--tools <dir>]
  node scripts/measure.ts live <origin> --out <file> [--runs 5] [--widths 390,1280,2560] [--tools <dir>]
  node scripts/measure.ts table <file>
  node scripts/measure.ts compare <first file> <second file>`;

function isResults(value: unknown): value is Results {
  return (
    typeof value === "object" &&
    value !== null &&
    "meta" in value &&
    "samples" in value &&
    Array.isArray(value.samples)
  );
}

async function readResults(path: string): Promise<Results> {
  const value: unknown = JSON.parse(await readFile(path, "utf8"));
  if (!isResults(value)) {
    throw new Error(`${path} is not a results file.`);
  }
  return value;
}

async function table(path: string): Promise<void> {
  const { meta, samples } = await readResults(path);
  const cells = cellsOf(samples);
  console.log(
    `${meta.kind}, ${meta.origin}, commit ${meta.commit}, ${String(meta.runs)} runs, ${meta.startedAt} to ${meta.finishedAt}\n`,
  );
  console.log(tableMarkdown(cells));
  console.log(`\n${fontTableMarkdown(cells)}`);
  console.log("\n| Target | Met | Detail |\n| --- | --- | --- |");
  for (const { target, met, detail } of evaluateTargets(cells)) {
    console.log(`| ${target} | ${met ? "Met" : "Not met"} | ${detail} |`);
  }
}

async function compare(firstPath: string, againPath: string): Promise<void> {
  const [first, again] = await Promise.all([readResults(firstPath), readResults(againPath)]);
  const { compared, disagreements } = compareRuns(cellsOf(first.samples), cellsOf(again.samples));
  console.log(
    `${String(compared - disagreements.length)} of ${String(compared)} comparisons agree.`,
  );
  for (const { cell, metric, first: one, again: two } of disagreements) {
    console.log(`Disagrees: ${cell}, ${metric}: ${one} then ${two}`);
  }
  process.exitCode = disagreements.length === 0 ? 0 : 1;
}

async function main(): Promise<void> {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      out: { type: "string" },
      runs: { type: "string", default: "5" },
      widths: { type: "string", default: VIEWPORTS.map(({ width }) => width).join(",") },
      tools: { type: "string", default: DEFAULT_TOOLS },
      pages: { type: "string", default: "" },
    },
  });
  const [command, first, second] = positionals;
  const pages = values.pages.split(",").filter((name) => name !== "");
  const unknown = pages.filter((name) => !isPageId(name));
  if (unknown.length > 0) {
    console.error(`--pages takes the walk's pages: ${Object.keys(PATHS).join(", ")}.`);
    process.exit(2);
  }
  const options: Options = {
    runs: Number(values.runs),
    widths: values.widths.split(",").map(Number),
    tools: values.tools,
    out: values.out ?? "",
    pages: pages.filter((name) => isPageId(name)),
  };
  if (command === "table" && first !== undefined) {
    await table(first);
  } else if (command === "compare" && first !== undefined && second !== undefined) {
    await compare(first, second);
  } else if (command === "local" && options.out !== "") {
    await measureLocal(options);
  } else if (command === "live" && first !== undefined && options.out !== "") {
    await measureLive(first, options);
  } else {
    throw new Error(`Not a command this tool knows.\n${USAGE}`);
  }
}

await main();
