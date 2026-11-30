# Markdown checks

RFC 2119 keywords; the capitals are load-bearing.

Every Markdown file in the repository, including the READMEs under `fixtures/` and excluding what
`.gitignore` excludes and the `.claude` and `.tools` folders, passes three checks (D30, D69). **CI
runs them as `.github/workflows/markdown.yml` on every pull request and every push to `main`, and a
finding in any of them MUST fail the run.** No check MAY be left to warn without failing (D30).

## Run them

- **One command runs all three:** `npm run lint:md`, from the repository's root. It needs the Node
  in `.nvmrc`, `npm ci --ignore-scripts` once, and `curl`, which `scripts/install-lychee.sh` uses
  for the pinned lychee on its first run. Nothing is installed outside the repository: the npm
  packages go to `node_modules/` and lychee to `.tools/`, and both are ignored by git.
- **Each check alone:**
  - `npm run lint:md:structure` runs `markdownlint-cli2`, with the custom rule.
  - `npm run test:md` runs the tests of the custom rule and of lychee's offline mode.
  - `npm run lint:md:links` runs lychee, through `scripts/lychee.sh`.
- **`npm run fix:md` MAY fix a finding of the capital rule** by capitalizing the word, and the
  findings of the default rules that have a fix. It takes the same files as `lint:md:structure`,
  and so leaves the test fixtures alone. **A person MUST NOT run `markdownlint-cli2 --fix` with
  other globs**, since it rewrites the fixtures and breaks the tests. Read the diff.

## The three checks

1. **`markdownlint-cli2` 0.24.2 (markdownlint 0.42.2)**, from `package.json` and
   `package-lock.json`, with its default rules on: strict first, as D30 asks. Its configuration is
   `.markdownlint-cli2.jsonc`, which lists each rule changed with its reason.
2. **`lychee` 0.24.2**, a release binary pinned in `scripts/install-lychee.sh` by version and by a
   SHA-256 for each of x86_64 (CI's runner) and aarch64 (the laptop and the host). It checks every
   relative link and every `#heading` anchor in every Markdown file. Its configuration is
   `lychee.toml`.
3. **The capital rule, IW001 `capital-line-start`**, in `tools/markdown/capital-line-start.mjs`: a
   custom `markdownlint` rule for AGENTS.md's "every line, bullet and table cell that is a phrase
   MUST start with a capital".

## What each rule changed, and why

**A rule MAY be turned off or changed only when it costs more than it is worth, and each one MUST
be listed in the configuration with a one-line reason** (D30). A rule MUST NOT be turned off only
because existing text breaks it, when fixing the text is cheap.

| Where | Change | Reason |
| --- | --- | --- |
| MD013, line length | 100 columns, not 80 | This repository's line length |
| MD013 | Tables are exempt | A table row cannot wrap, and the long cells would have to be cut |
| MD013 | Code blocks are exempt | A code block shows text as it is, such as a log line or a command |
| MD013 | Headings are exempt | A heading cannot wrap, and a decision's title is cited by its anchor |
| `capital-line-start` | `allowedWords` holds `agentspace` | Lowercase by its own spelling |
| MD041, `CLAUDE.md` only | An inline comment, not a configuration change | Its one line imports AGENTS.md |

**No other rule is changed.** A rule MAY be silenced in one place only with an inline comment that
names the rule and gives the reason (D30), as `CLAUDE.md`'s first line does.

## The capital rule

**The rule checks the first word of each paragraph, heading (ATX or Setext), list item, quotation
and table cell, and the lines that continue a wrapped paragraph are not checked.** Fenced and
indented code, HTML and link reference definitions are not prose. The carve-outs follow the table
in the global instructions' "A line a human reads starts with a capital". A start is left alone when
it is:

- **Not a letter:** a digit, a quotation mark, a symbol, or the start of a code span, an image or an
  autolink. **An identifier, a flag or a path MUST be written as a code span** (`cargo build`,
  `--no-eject`, `C:\Travel\GPX`), which the rule leaves alone.
- **A word that is plainly an identifier or a path** without code formatting: it holds a digit, a
  slash, an underscore, a colon, an equals sign or a dot inside the word, or a capital after its
  first letter (`docs/decisions.md`, `githubRepository`, `v0.4`). **A hyphen is not enough**:
  "read-only" and "well-known" are ordinary words, so an identifier such as `x-amz-date` MUST be
  written as a code span. "e.g." and "i.e." are not identifiers either, and a phrase MUST NOT open
  with either.
- **A word in `allowedWords`**, for a name that is lowercase by its own spelling.

**A plain lowercase word such as "cargo" is a finding.** Write it as `cargo`, or capitalize it.

## How the checks are proved

**A check that finds nothing is not shown to find anything**, so each check has a proof that runs
in CI (`npm run test:md`, with the fixtures in `tools/markdown/fixtures/`; the fixtures are not
linted, since `bad.md` is bad on purpose).

- **The capital rule** is run on `bad.md`, whose lines ending in BAD it MUST find and no others,
  and on `good.md`, whose carve-outs it MUST NOT find. It is run twice: through markdownlint's
  API, and as `markdownlint-cli2` with the repository's own configuration, so that a misspelled
  path to the rule fails the test instead of reading as a clean run.
- **`lychee` makes no request to any site.** `lychee.toml` sets `offline = true`, lychee's switch
  that "blocks network requests", and `scheme = ["file"]`, which keeps it from testing any link that
  is not a local file. Either one alone is enough, and neither MAY be removed. The test starts a
  server on the loopback address, writes a Markdown file that links to it, and runs lychee with
  `lychee.toml`: the server MUST see no request. A control run without those two settings MUST reach
  the server, which shows that a request would have been seen. **No request to a cruise line MAY be
  made, by this check or any other.**
- **`lychee` does find a broken link:** the same test writes a missing file and a missing heading
  anchor, and expects both reported.

## Raising a version

- **`markdownlint-cli2`:** change `package.json`, run `npm install --save-exact --ignore-scripts`
  and commit the lockfile. The version MUST stay exact.
- **`lychee`:** change `LYCHEE_VERSION` and both checksums in `scripts/install-lychee.sh`, taken
  from the release's own `.sha256` assets. **No other file MAY name its version.**
- **Each bump MUST be its own change**, and `npm run lint:md` MUST pass with it.
- **`npm audit` reports a low advisory in `katex`**, which `markdownlint` reaches through its math
  extension. The checks run only on this repository's own files and on no input from outside, and
  `katex` renders nothing here, so the advisory MAY stay until markdownlint moves off it.
