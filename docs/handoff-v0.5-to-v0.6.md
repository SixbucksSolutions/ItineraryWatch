# Handoff: from v0.5 Norwegian to v0.6 Summaries

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-01, about 12:40pm EST, by the architect that ran v0.5**, for the architect that
> starts v0.6 after Terry's `/clear` (D65), in this session or a new one. It assumes you have read
> [AGENTS.md](../AGENTS.md). It is a snapshot of one epic's end; the standing handoff is
> [docs/handoff-architect.md](handoff-architect.md), and where they disagree, that file,
> AGENTS.md and `docs/decisions.md` win, and the disagreement is a bug to fix here.

## The short version

- **v0.5 Norwegian is done** (D95). Terry ran `history-show.yml` and checked one Norwegian sailing
  day by day against its page, and accepted the demo at about 12:30pm EST on 2026-12-01. Epic card
  #27 and story cards #51 to #54 are in Ready For Review; completing them is Terry's.
- **ItineraryWatch now checks both of Terry's searches on its own, once a UTC day, each on its own
  schedule** (D91): Celebrity's at 10:00am UTC and Norwegian's at 10:15am UTC. Both ran on
  2026-12-01 and are recorded. **Norwegian's first comparison with a day before is 2026-12-02
  10:15am UTC, and Terry accepted the demo before it**: checking it is your first job.
- **The repository is public, under the MIT License** (D92), since 2026-12-01 4:42pm UTC. The
  account id is a repository secret, masked in every log, and the old runs' logs are deleted.
- **v0.6 Summaries is next and not laid out.** Nothing of it has started: no stories, no cards, no
  milestone, no turn lease. Its stories MUST NOT be laid out until Terry says so (D18, D42).
- **No dev lead, no turn lease and no milestone is open.** `scripts/milestones.json` is empty, and
  the keeper's reporter keeps running on it.

## Start here

**Do these in order.**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then
   [docs/handoff-architect.md](handoff-architect.md), then [docs/decisions.md](decisions.md) from D1
   to the end.** D87 to D95 were made during v0.5, on 2026-11-30 and 2026-12-01, and D92 to D94
   change how the work is run.
2. **Pull `main`**: it is at the commit that added this file, or later. Nothing was left unpushed
   on the host. Arm no mailbox watcher (D56).
3. **Send the keeper one line with `SendMessage`** saying you are back with fresh context. The
   keeper is the laptop session "ItineraryWatch Agentspace keeper (laptop)" (D78), session id
   `local_8e090051-42dd-4388-a7c6-07d5e1447fb2`; reply to the `from` on its messages.
4. **If it is past 2026-12-02 10:15am UTC, check the scheduled checks** of every UTC day since the
   last recorded one (2026-12-01), before anything else. Run `history-show.yml` once
   (`gh workflow run history-show.yml --ref main`), and **read its job summary from the run's page
   in Terry's Chrome** with Claude in Chrome (`tabs_context_mcp`, a new tab, `navigate`,
   `get_page_text`, then close the tab), since GitHub's API does not return a job summary. Expect
   Celebrity and Norwegian each read, with no change. Record them in
   [docs/runs/v0.5-norwegian.md](runs/v0.5-norwegian.md) (both) and
   [docs/runs/v0.4-history.md](runs/v0.4-history.md) (Celebrity's), and push. **If one is missing or
   failed**, that is the day's first job: tell Terry what the summary says.
5. **Then ask Terry whether to lay out v0.6's stories**, with [the design questions
   below](#v06-the-questions-to-settle-first) and a recommendation for each, one question at a time.

## Where v0.5 ended

| What | State |
| --- | --- |
| The epic | [docs/epics/v0.5.md](epics/v0.5.md), done (D95). Four turns on 2026-11-30 and 2026-12-01, PRs #48 to #54 and #57 |
| The code | The `norwegian` crate's `NorwegianAdapter` (D89, D90): a search, a sailings call per itinerary and an events call per sailing in the search's months, at most 49 requests within 780 seconds, each response's cache values reported. The checker checks one search an invocation, `{"search": n}` (D91). The probe runs both adapters; v0.2's Norwegian reader is gone. Celebrity checks each sailing's code and nights (D88) |
| AWS | Unchanged services: the two tables, the checker with **two schedules**, `itinerarywatch-checker-daily-0` and `-1`, 15 minutes apart (D91), the probe, the rehearsal and history functions, and the GitHub roles. No policy change in v0.5 |
| GitHub | Public (D92). Secrets `AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN`; no variables. The step logs of the 209 runs before 2026-12-01 4:30pm UTC of the five AWS workflows are deleted; the runs remain |
| The record | [docs/runs/v0.5-norwegian.md](runs/v0.5-norwegian.md): the probe's run, the demo's three runs, the scheduled checks of 2026-12-01 and the one GET of Norwegian's site, which was redirected |
| The history | Celebrity's search `3068bd77…defd4`: two checks, 6 sailings at version 1. Norwegian's `2ff0fe2a…62b2dfe`: one check, 13 sailings at version 1 |
| The host | The architect's lease at `s` (D80), no turn lease, disk at 32% of 32 GB. Only `main` is checked out; no worktree, build directory or dev lead is left |

## What changed in how the work runs, during v0.5

**Each is a decision or in AGENTS.md; `docs/handoff-architect.md` says how to apply it.**

- **Models by role** (D94, AGENTS.md): the keeper Sonnet/medium, the architect and every dev lead
  Opus/high. **Once a dev lead runs, check its model and effort with `get_session` before adding
  its milestone**, and raise them if lower.
- **The turn-cap backstop** (D93): once agentspace's #0297 is installed, a running turn's
  `cap_hours` holds the 2-hour idle backstop off, read from a copy of `scripts/milestones.json`
  that the keeper's reporter keeps. So every turn's milestone MUST carry its turn's budget.
- **A turn's boundary** (D80) did not restart the host on 2026-12-01, since the architect's and the
  turn's leases were both `s`; expect a restart, and the end of your session, when the sizes
  differ. Push the handoff before the keeper releases your lease.
- **Starting a dev lead:** the app refuses `start_session` on a turn a peer's message began, and
  shows no card while Terry is on Remote Control. Then ask Terry for a one-line go-ahead ("Start the
  dev lead"), and start it on his turn with `initiation: "user_asked"`.
- **A job summary is read in Terry's Chrome**, never from the host (above). Briefs that need one
  MUST say so.
- **Disk:** each story's Rust target directory is about 5 GiB; a dev lead MUST delete it as soon as
  its PR merges (D73). Two stories took the disk from 38% to 87% on 2026-11-30.
- **The repository is public** (D92): nothing committed MAY hold a secret, cookie value, account id
  or host address, and every workflow that assumes an AWS role MUST mask the account id
  (`infra/tests/test_workflows.py` holds them to it).

## v0.6: the questions to settle first

**[docs/roadmap.md](roadmap.md)'s v0.6, Summaries: the notifier on SES, the daily summary per watch
(D6), silence on a quiet day (D7), the failure notes and the owner's alert (D9).** Its demo: Terry
receives a real daily summary for a watch holding both lines; a quiet day sends nothing; a broken
search sends him an alert and notes itself in the summary. **These are the calls to put to Terry
before or while laying it out**, each with a recommendation:

- **Watches and users before v0.7.** Accounts come in v0.7, so v0.6 has no users or watches to
  read. The searches are configuration until v0.7 (D66); a watch (its title, its searches and its
  recipient) SHOULD be configuration too, in the same way, for v0.6.
- **When the summary is sent.** After the day's last scheduled check (10:15am UTC today); a
  separate schedule after the last one, or the last check triggering it, is the epic's call.
- **SES:** in `us-east-2` (D39), its sandbox, `itinerarywatch.com` verified through Cloudflare's
  DNS, and the family's addresses verified while in the sandbox: **Terry provides these**
  (the roadmap's "What Terry provides"), and the policy and the boundary MUST be widened for SES in
  the same change (D47).
- **The owner's alert**: D9 leaves open how often the owner is emailed while a search keeps
  failing. v0.6 MUST settle it.
- **Dates and times in the email** (D67's open point): whether the emails follow the web UI's
  format, and in which time zone a check's time is shown.
- **A sailing's link in an email**: Norwegian's itinerary pages redirect a plain GET of a guessed
  URL to a generic page (`docs/runs/v0.5-norwegian.md`, "Surprises"), so a link MUST come from
  something Norwegian gives, never be built. **Correction, 2026-12-01:** this file said Celebrity's
  search results carry their own links. They do not, as read: the adapter's `cruiseSearch` query
  asks for no URL, and D5's example is a page URL Terry gave.

**Settled with Terry on 2026-12-01, in D96**, and laid out as [docs/epics/v0.6.md](epics/v0.6.md)
(D97).

## Waiting on Terry

- **Completing cards #27 and #51 to #54** (#48 to #50 are completed).
- **Protecting `main`**, now that the public repository's plan allows it (D50, D92).
- **The stale branch `claude/e0.4-t01-s02-cleanups-wip`** on GitHub, superseded by PR #38.
- **On the host's disk, from v0.2:** 16 old local story branches, whose content is on `main`, and
  one researcher's notes file under `.claude/`. Deleting them is his call.
- **D83, for v0.7:** caching the API's per-user responses in the browser only.

## Open points carried forward

- **The searches are for January 2028**: the probe's and the checker's MUST move to a later month
  before their sailings have sailed.
- **A `SCENIC` Norwegian event has not been seen** (D90): the first one SHOULD be checked against
  Norwegian's page.
- **Norwegian's cache**: no request gets a fresh copy past Akamai's, and none MAY try (D89); each
  read reports its cache values, so a stale copy can be spotted.
