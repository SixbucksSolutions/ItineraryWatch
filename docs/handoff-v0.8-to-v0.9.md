# Handoff: from v0.8 Web app to v0.9 Owner and self-hosting

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-06, about 9:10pm EST, by the architect that ran v0.8**, for the architect that
> starts v0.9 after Terry's `/clear` (D65), in this session or a new one. It assumes you have read
> [AGENTS.md](../AGENTS.md). It is a snapshot of one epic's end; the standing handoff is
> [docs/handoff-architect.md](handoff-architect.md), and where they disagree, that file,
> AGENTS.md and `docs/decisions.md` win, and the disagreement is a bug to fix here.

## The short version

- **v0.8 Web app is accepted** (D146): Terry moved epic card #76 and story cards #77 to #88 to
  Completed at 9:06pm EST on 2026-12-06. Its twelve stories merged in six turns, PRs #81 to #96,
  and its demo and T06's check are recorded in [docs/runs/v0.8-web-app.md](runs/v0.8-web-app.md).
- **One check is left, step g**: the first real summary's links, each an id link,
  `/sailings/<uuid>` (D144, 2). It is due from the notifier's run at 10:30am UTC on 2026-12-07, but
  a real summary is sent only on a UTC day when Terry's searches changed, so it may be days away.
  **It does not reopen v0.8** (D146).
- **ItineraryWatch now has a web app** at `https://itinerarywatch.com`: Google or password sign-in
  through Clerk's Account Portal, a user's watches made, changed and removed, the time zone set from
  the browser's, `/privacy`, and each sailing's history page at `/sailings/<uuid>`, linked from the
  summaries. The API at `https://api.itinerarywatch.com` serves JSON only; its `/` is the one 404.
- **v0.9 Owner and self-hosting is next and not laid out.** **Its stories MUST be laid out and
  approved by Terry before any turn starts** (D18, D42), and the `v0.9` milestone starts only on his
  approval.
- **The architect MUST NOT write code** (D118): every change to code, tests, infrastructure or
  workflows is a dev lead's, on the host. The architect writes decisions, handoffs, briefs, epics
  and the milestone file, and reviews and merges every PR.
- **No dev lead and no milestone is open**: T06's dev lead is archived, and
  `scripts/milestones.json` is empty. The keeper was told to send `stop` for `v0.8-T06` and `v0.8`.

## Start here

**Do these in order.**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then
   [docs/handoff-architect.md](handoff-architect.md), then [docs/decisions.md](decisions.md) from D1
   to the end, then [docs/roadmap.md](roadmap.md) and [docs/epics/v0.8.md](epics/v0.8.md).** D120
   to D146 were made during v0.8, on 2026-12-05 and 2026-12-06.
2. **Pull `main`**: it is at the commit that added this file, or later. Arm no mailbox watcher
   (D56).
3. **Send the keeper one line with `SendMessage`** saying you are back with fresh context. The
   keeper is the laptop session "ItineraryWatch Agentspace keeper (laptop)" (D78), session id
   `local_8e090051-42dd-4388-a7c6-07d5e1447fb2`; reply to the `from` on its messages. Ask it to
   confirm that `stop` was sent for `v0.8-T06` and `v0.8`.
4. **If Terry has had a real summary since 10:30am UTC on 2026-12-07, do step g first**: ask him to
   paste its text and open one of its links, one step per turn. Each link MUST be
   `https://itinerarywatch.com/sailings/<uuid>` and open its sailing's page while signed in; its
   subject MUST NOT start "Rehearsal: ". **The record's step g is written by a dev lead or in a PR
   of the architect's own** (a record, not code, D118), with ids shortened to 8 hexadecimal digits
   and no address, token or Clerk id (D92).
5. **Then lay out v0.9 with Terry**: put [the questions below](#v09-the-questions-to-settle-first)
   to him one at a time, each with a recommendation, record each answer as a decision, then write
   `docs/epics/v0.9.md` in v0.8's shape (its rules, design calls, "What Terry provides", stories,
   turns, milestone caps and plan block) and ask him to approve it. **No turn starts before he
   does.**

## Where v0.8 ended

| What | State |
| --- | --- |
| The epic | [docs/epics/v0.8.md](epics/v0.8.md), twelve stories in six turns, epic card #76, cards #77 to #88, PRs #81 to #96 (D120 to D146), all Completed. T06 was added during the demo on Terry's word (D140, D141). Every turn's dev lead is archived; its cap was 38 hours (D141) |
| The web app | Svelte 5 on Vite in `web/`, deployed by `deploy.yml`'s `web` job to the Worker `itinerarywatch-web` on `itinerarywatch.com`, with Terry's Cloudflare token, held by that job alone (D126) |
| Sign-in | Clerk's production instance, by invitation only; its Account Portal at `accounts.itinerarywatch.com`, whose three fallbacks are `https://itinerarywatch.com/` (D139). The API's `azp` allows the web origin alone. Google's consent screen is In production (D136) |
| The API | `https://api.itinerarywatch.com`: the user's and watches' routes, `GET /sailings/{id}?user=` and `GET /sailings?watch=` (D125, D143), CORS answered by the function with 204 (D127), and a warming invocation every 3 minutes (D129, D133). It serves no page and holds no publishable key (D139) |
| Sailing ids | Each sailing has a random UUIDv4 (D140, D145), made when a check first lists it, with a lookup `SAILINGID#<uuid>` (D143). The backfill `itinerarywatch-sailing-ids` runs in `deploy.yml`'s `sailing-ids` job on every deploy and finds nothing after the first; **a later story MAY remove it**. A version stays numbered under its sailing (D142) |
| The summaries | Each new, changed and removed sailing links to `/sailings/<uuid>` by the live table's id; a sailing with none, or whose id cannot be read, goes unlinked and the run warns, and the summary is still sent (D141, D144) |
| Email | `privacy@itinerarywatch.com` forwards to Terry through Cloudflare Email Routing (D136). SES is still in its sandbox (D119) |
| AWS policies | Unchanged in v0.8: `itinerarywatch-boundary` v3, and `itinerarywatch-cfn-exec-2` v5, **at IAM's limit of five versions**: its next change MUST first have Terry delete an old version (D117) |
| The record | [docs/runs/v0.8-web-app.md](runs/v0.8-web-app.md): steps a to f and T06's check done, step g due |
| The host | The architect's lease at `s` between turns (D80). Leftover worktrees under `.claude/worktrees/`: `affectionate-cerf-27b5cb`, `beautiful-villani-163d39`, `epic-herschel-5ef51c`, `v08-t04-27e8c6` and `v08-t05-d21f4b`, and old local branches back to v0.1. **None is in use**; removing them is Terry's word |

## What v0.8 taught about running the work

- **A turn MAY be added during a demo**, and SHOULD be one story when one merge must switch
  everything together, so that no deploy leaves the web app calling a route that is gone (D141).
- **Check the milestone file before working out a cap**: D141 first gave 24.25 hours from D107's
  sum and missed Terry's hand-set 32.2 (D131).
- **Relay evidence, not estimates**: times the architect estimated for steps c and d ran 10 to 20
  minutes late against the runs' own timestamps. Prefer a run's or a screenshot's time, and mark an
  estimate "about".
- **A workflow's log does not show what a Lambda logs only to itself**: the notifier's unlinked and
  unread-id counts are in its own log, which no agent reads (D43). The email is the proof.
- **Terry sometimes pastes into the keeper's session** what is meant for the architect. The keeper
  relays it; the architect reads the run or the page itself before recording it.
- **Terry wants one step per turn, with a direct link** to the workflow or page, and nothing else
  in between. Side-session notes in the middle confuse the step; keep them to one line.
- **`start_session` is refused on a turn another session's message began**: after the keeper's
  GO-AHEAD, Terry says "Start the T0n dev lead" in the architect's session.
- **`archive_session` needs Terry's own yes in the architect's session**, never a relayed one. A
  hook adds a `session` label to the call: when the first call is refused for it, send the same call
  again with that label, exactly as the refusal gives it.
- **A PR's branch name is not the session's branch**: read `headRefName` before deleting it.
- **Lint before every push of `docs/`**: run `npm run lint:md` and push only if it passes.

## v0.9: the questions to settle first

**[docs/roadmap.md](roadmap.md)'s v0.9, Owner and self-hosting: the owner's views and settings
(failing searches, how often the owner is alerted, the checker's limits on the cruise lines),
everything an instance needs as configuration (D3), and setup documentation for a fresh AWS,
Cloudflare and Clerk account.** Its demo: Terry sees a broken search on his owner page and changes
his alerts; then a new instance is set up from nothing by following the documentation alone. **These
are the calls to put to Terry**, each with a recommendation:

- **Who the owner is on the web**: today the owner is the `OWNER` item naming Terry's `userId`
  (D104, D113). Whether the web app shows an owner page only to that user, at what path, and
  whether the API's owner routes answer the one 404 to anyone else.
- **The owner's view of failing searches**: what it lists (every search across all watches, each
  with its last check, its D9 reason and its last success), how far back, and whether a search with
  no watch left is shown.
- **How often the owner is alerted** (D96, 4): today an alert goes on a search's first failing day,
  while it keeps failing, and on the day it recovers. Which settings to offer, where they are
  stored, and their default.
- **The checker's limits on the cruise lines**: which limits the owner sees or sets (the queue's
  concurrency, requests a search, a day's searches a line), and whether a change is live without a
  deploy.
- **Everything an instance needs as configuration** (D3): an inventory of every value that is
  Terry's today (the domain, the web origin, Clerk's issuer and keys, SES's sender, the region, the
  certificate, the Cloudflare zone, the table names), and where each lives: CDK context,
  `web/instance.json`, GitHub variables and secrets. **Nothing MAY depend on Terry's own accounts.**
- **The setup documentation's demo**: "a new instance is set up from nothing" needs a second AWS
  account, a Cloudflare zone and a Clerk instance. Whether Terry runs it himself in fresh accounts,
  someone else does, or a review of the documentation against a dry run stands in, and what it
  costs him.
- **The bootstrap's policies**: a fresh account needs the scoped policies (D47); `cfn-exec-2` is at
  IAM's version limit (D117), and `acm:RequestCertificate` SHOULD be dropped at its next change
  (D115).
- **The backfill job**: whether v0.9 removes `deploy.yml`'s `sailing-ids` job, or a fresh instance
  keeps it as its first deploy's step.
- **The searches' month**: Terry's searches, the probe's and the checker's are for January 2028,
  and MUST move to a later month before their sailings have sailed. Whether v0.9 does it.
- **What Terry provides first**: likely the fresh accounts for the self-hosting demo, and his word
  on each setting's default.

## Waiting on Terry

- **Deleting an old version of `itinerarywatch-cfn-exec-2`** before its next change (D117).
- **Protecting `main`** (D50, D92), and **the stale branch `claude/e0.4-t01-s02-cleanups-wip`** on
  GitHub, superseded by PR #38.
- **The host's leftover worktrees and old local branches** ("Where v0.8 ended", The host).

## Open points carried forward

- **Step g of v0.8's demo**, above.
- **Terry's dad joins after v1.0** (D119): his invitation and his SES verification wait; he signs
  in with a password (docs/roadmap.md, v1.0).
- **A `SCENIC` Norwegian event has not been seen** (D90): the first one SHOULD be checked against
  Norwegian's page.
- **Norwegian's cache**: no request gets a fresh copy past Akamai's, and none MAY try (D89).
- **A cruise line's itinerary product is not modelled** (D142); an epic that wants it MUST propose
  it on its own.
- **For v1.0:** SES's production access, a custom MAIL FROM domain with its SPF record, and the
  family's addresses verified.
