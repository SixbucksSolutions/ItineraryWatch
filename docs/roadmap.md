# Roadmap: the epics from v0.2 to v1.0, on AWS

RFC 2119 keywords; the capitals are load-bearing.

**Status: the replanned roadmap, approved by Terry on 2026-11-29 (D42).** It replaces the roadmap
D18 and D19 approved, after v0.1 was aborted (D36) and the backend moved to AWS in Rust (D34, D35,
D37 to D40). D18's shape stands: one epic per version, each ending with a demo, at epic level only;
**an epic's stories MUST NOT be laid out until Terry says so.**

## How to read it

- **Each epic MUST end with a demo Terry can watch**, and the epic is done when he has seen it.
- **Each epic builds on the ones before it**, in the order given. Changing the order is Terry's call.
- **v0.1 keeps its number and is not reused** (D36). The epics run v0.2 to v0.12, then v1.0 (D19,
  D161, D206, D207).
- **The platform:** the backend in Rust on AWS Lambda in `us-east-2`, DynamoDB, a daily schedule,
  SES, and the infrastructure in CDK in Python (D34, D35, D37 to D39); the Svelte frontend built and
  served by Cloudflare (D40); DNS on Cloudflare; sign-in through Clerk (D17).
- **v0.1's findings carry forward** (`docs/research/`, `docs/runs/`): each line's API, Celebrity's
  `Brand` header and browser-like `User-Agent` (D24), Norwegian's market, and the rule that results
  from another market are a failed read (D9, D33).

## The epics

| Version | Epic | What it delivers | The demo |
| --- | --- | --- | --- |
| v0.2 | Reach on AWS | The Rust workspace and the CDK app in Python, with CI (rustfmt, clippy pedantic, tests, CDK synth) and a deploy to Terry's AWS account in `us-east-2` from GitHub Actions; a Rust Lambda that reads a Celebrity search and a Norwegian search with plain requests, after proving its HTTP client is not refused by Akamai (D35); and v0.1's Worker, its Cloudflare token and secrets taken down (D36) | Terry invokes the probe and sees both lines' sailings, in the US market, read by plain requests from AWS |
| v0.3 | Celebrity | The Celebrity adapter in Rust: a search URL in, common sailing records out (D5), with each day's port and times, or a failure (D9) | The adapter reads the Jan 2028 Caribbean search and shows its sailings, the Eclipse sailing of 2028-01-17 among them, with every day matching Celebrity's page |
| v0.4 | History | The DynamoDB table (D37), the sailing history (D10) and its comparison (D11), and a daily scheduled check, once each UTC day | Scheduled checks of a Celebrity search build a history; a changed, a new and a removed sailing each show as such; a failed check adds nothing |
| v0.5 | Norwegian | The Norwegian adapter in Rust, its search and sailings calls, its durations checked, and its market checked on every read, feeding the same history | A Norwegian search's sailings are read, stored and compared alongside Celebrity's |
| v0.6 | Summaries | The notifier on SES: the daily summary per watch (D6), silence on a quiet day (D7), the failure notes and the owner's alert (D9) | Terry receives a real daily summary for a watch holding both lines; a quiet day sends nothing; a broken search sends him an alert and notes itself in the summary |
| v0.7 | Accounts | The REST API on API Gateway in `us-east-2` (D13, D40) and sign-in through Clerk (D17): invitations, password and Google login, and watches made, changed and removed through the API | Terry invites a user, who signs in with a password; another signs in with Google; each manages their own watches and sees no one else's |
| v0.8 | Web app | The Svelte frontend on Cloudflare at `itinerarywatch.com` (D40): sign-in, watches, and each sailing's history page, linked from the summaries | Terry signs in on the web, makes "Jan 2028 (Caribbean)" with both lines' searches, and opens a sailing's history from a link in his summary |
| v0.9 | Owner and self-hosting | The owner's views and settings (failing searches, how often the owner is alerted, the checker's limits on the cruise lines), everything an instance needs as configuration (D3), and setup documentation for a fresh AWS, Cloudflare and Clerk account | Terry sees a broken search on his owner page and changes his alerts; then a new instance is set up from nothing by following the documentation alone |
| v0.10 | Setup in one command | One values file and one command, `uv run itinerarywatch setup`, that sets an instance up with the owner's own sign-ins, and `teardown` that removes it, best effort and proved on Terry's accounts (D161, D171) | Terry sets a throwaway instance up with the command in under 30 minutes of his time, signs in as its admin, sees its first scheduled check, and tears it down with one command |
| v0.11 | Loose ends | What is left over from earlier epics, held in epic card #114 (D206, D218): old worktrees and branches gone; Cloudflare's Legacy Workers permission replaced on the live site and in the setup command; the command's first admin, `status`, teardown messages and guide put right | Terry sets a throwaway instance up and tears it down again with the corrected command and guide; the live site deploys with its new token; the worktree and branch lists hold only `main` and work in progress |
| v0.12 | Beautification | A heavy pass over the web app's whole customer experience, to a modern look and feel: one consistent design in CSS, the Inter font, clean transitions, nothing that pops or flickers as a page loads or changes, and a fast first load (D207); an admin acting as another user (D212) | Terry opens the app on their 27-inch 1440p screen, in light and dark, goes from home to a changed sailing and back with no pop or flicker, and acts as a second user to add a watch for that user (D238) |
| v1.0 | Family launch | Terry's instance in production, his family invited, and real searches checked daily | A week of real daily summaries reaches Terry's family, and his dad signs in with his password |

## What Terry provides first

| Before | Terry provides |
| --- | --- |
| v0.2 | An AWS account for the instance, with an IAM role that GitHub Actions MAY assume through OIDC to deploy the CDK app in `us-east-2`, and its account id |
| v0.6 | SES in `us-east-2` with `itinerarywatch.com` verified through Cloudflare DNS, and the family's addresses verified while SES is in its sandbox |
| v0.7 | Clerk's application, and Google's OAuth client (D17) |
| v0.8 | `itinerarywatch.com` moved to Cloudflare (D39) |

## Not in v1.0

These MAY come later, and the v1.0 design SHOULD NOT rule them out:

- **Cruise lines beyond Celebrity and Norwegian** (D2).
- **Open registration** (D3).
- **Seeing a ship swap as a change**, not as a sailing removed and another added (D11's known limit).
- **Making this repository public**, which stays Terry's call.
- **A finished teardown that deletes the owner's own Cloudflare token as its last act** (D230).
- **The daily emails in the web app's look**, as HTML beside their plain text (D238).
- **ESLint beside `oxlint`**, once `typescript-eslint` supports TypeScript 7.1 (D29, D238).
