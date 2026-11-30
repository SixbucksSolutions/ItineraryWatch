// Proves the capital-line-start rule finds what it must, before anyone trusts a clean run of it
// (Terry's lesson of 2026-08-06: a check that finds nothing is not shown to find anything).
//
// RFC 2119 keywords; the capitals are load-bearing.
// Two tests MUST stay: one calls the rule through markdownlint's API, and one runs the
// `markdownlint-cli2` command with the repository's own configuration, so that a mistake in the
// configuration, such as a misspelled path to the rule, fails here instead of reading as a clean
// run. Each line of `fixtures/bad.md` that the rule MUST find ends in the word BAD, and no other
// line of it MAY be found. `fixtures/good.md` holds the carve-outs and MUST yield no finding.
//
// Run it with `npm run test:md`.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { lint } from "markdownlint/promise";
import rule, { findLowercaseStart } from "./capital-line-start.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const fixtures = new URL("./fixtures/", import.meta.url);
const badPath = "tools/markdown/fixtures/bad.md";
const goodPath = "tools/markdown/fixtures/good.md";

const badLines = readFileSync(new URL("bad.md", fixtures), "utf8").split("\n");
const expected = badLines.flatMap((line, index) => (line.includes("BAD") ? [index + 1] : []));

test("The fixture itself holds the lines the test expects", () => {
  // Guards the test against an emptied fixture, which would pass for the wrong reason.
  assert.ok(expected.length >= 15, `Only ${expected.length} lines are marked BAD.`);
});

async function findings(path, config) {
  const results = await lint({
    files: [fileURLToPath(new URL(path, fixtures))],
    customRules: [rule],
    config: { default: false, "capital-line-start": config },
  });
  return Object.values(results)[0].map((error) => error.lineNumber);
}

test("The rule finds every known lowercase line through the API", async () => {
  assert.deepEqual(await findings("bad.md", true), expected);
});

test("The rule finds none of the carve-outs through the API", async () => {
  assert.deepEqual(await findings("good.md", { allowedWords: ["agentspace"] }), []);
});

test("A lowercase word the configuration does not allow is found", async () => {
  // The same carve-out line, without `allowedWords`, MUST be found: the option does the work.
  assert.deepEqual(await findings("good.md", true), [29, 48]);
});

function cli(path) {
  try {
    const stdout = execFileSync("node_modules/.bin/markdownlint-cli2", [path], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    return { status: 0, output: stdout };
  } catch (error) {
    return { status: error.status, output: `${error.stdout}${error.stderr}` };
  }
}

function capitalFindings(output) {
  return [...output.matchAll(/^(\S+?):(\d+)(?::\d+)? error IW001\//gmu)].map((m) => Number(m[2]));
}

test("The repository's configuration loads the rule and finds the known lines", () => {
  const { status, output } = cli(badPath);
  assert.equal(status, 1, output);
  assert.deepEqual(capitalFindings(output), expected, output);
});

test("The repository's configuration finds none of the carve-outs", () => {
  const { output } = cli(goodPath);
  assert.deepEqual(capitalFindings(output), [], output);
});

test("The first word's case is judged as the carve-outs say", () => {
  const found = (text) => findLowercaseStart(text, new Set()) !== null;
  for (const text of ["lowercase", "(parenthesised) x", "**bold** x", "e.g. x", "the `code`", "read-only x", "well-known x"]) {
    assert.ok(found(text), text);
  }
  for (const text of ["Fine", "49 tagged", "--flag", "`code`", "docs/a.md", "`x-amz-date`", "iPhone"]) {
    assert.ok(!found(text), text);
  }
});
