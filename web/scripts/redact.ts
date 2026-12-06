// Redacts what a public deploy log MUST NOT show from one line of wrangler's output
// (E0.8-T01-S01, D92). RFC 2119 keywords; the capitals are load-bearing.
//
// The repository is public, so `deploy.yml`'s log is too. Wrangler prints the Cloudflare API's own
// error text verbatim, which no review of wrangler's code can bound, so every line it prints is
// passed through `redact` before it reaches the log:
// - **An email address**, such as the one in an account's default name, "<address>'s Account".
// - **A 32-character hexadecimal id**, the form of Cloudflare's account, user and zone ids. GitHub
//   also masks the account id, a secret, but only in the exact form it was set.

const ADDRESS = /[^\s@'"<>()[\]]+@[^\s@'"<>()[\]]+\.[A-Za-z]{2,}/gu;
const HEX_ID = /(?<![0-9A-Fa-f])[0-9A-Fa-f]{32}(?![0-9A-Fa-f])/gu;

/** Return `line` with every email address and every 32-character hexadecimal id replaced. */
export function redact(line: string): string {
  return line.replaceAll(ADDRESS, "[address]").replaceAll(HEX_ID, "[id]");
}
