# Handoff: from v0.6 Summaries to v0.7 Accounts

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-02, about 11:00am EST, by the architect that ran v0.6**, for the architect that
> starts v0.7 after Terry's `/clear` (D65), in this session or a new one. It assumes you have read
> [AGENTS.md](../AGENTS.md). It is a snapshot of one epic's end; the standing handoff is
> [docs/handoff-architect.md](handoff-architect.md), and where they disagree, that file,
> AGENTS.md and `docs/decisions.md` win, and the disagreement is a bug to fix here.

## The short version

- **v0.6 Summaries is done** (D103). Terry accepted it on 2026-12-02 after T04's demo, and moved
  epic card #28 and story cards #56 to #62 to Completed himself.
- **ItineraryWatch now emails on its own**: each UTC day, Celebrity's search is checked at 10:00am
  UTC, Norwegian's at 10:15am UTC, and the notifier decides Terry's watch at 10:30am UTC, emailing
  him a summary when a sailing changed and the owner's alert when a search fails, changes how it
  fails, keeps failing a week or recovers (D96). Its first scheduled run, 2026-12-02, was quiet.
- **SES is in its sandbox until v1.0**, sending from `summaries@itinerarywatch.com`, with Terry's
  own address its one verified recipient. His dad joins at v1.0.
- **v0.7 Accounts is next and not laid out.** Its stories MUST NOT be laid out until Terry says so
  (D18, D42).
- **No dev lead, no turn lease and no turn milestone is open**, once the keeper has stopped
  `v0.6-T04` and `v0.6`; `scripts/milestones.json` is empty.

## Start here

**Do these in order.**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then
   [docs/handoff-architect.md](handoff-architect.md), then [docs/decisions.md](decisions.md) from D1
   to the end.** D96 to D103 were made during v0.6, on 2026-12-01 and 2026-12-02.
2. **Pull `main`**: it is at the commit that added this file, or later. Arm no mailbox watcher
   (D56).
3. **Send the keeper one line with `SendMessage`** saying you are back with fresh context. The
   keeper is the laptop session "ItineraryWatch Agentspace keeper (laptop)" (D78), session id
   `local_8e090051-42dd-4388-a7c6-07d5e1447fb2`; reply to the `from` on its messages.
4. **If it is past 10:30am UTC on a day not yet looked at, read the day's scheduled runs**: one
   `history-show.yml` and one `summary-run.yml` with `day`, each job summary read in Terry's Chrome
   or pasted by him. **Never make a day run between 12:00am UTC and 10:30am UTC**: it decides a day
   with no checks, alerts the owner for every search and claims the day ahead of the schedule
   ([infra/README.md](../infra/README.md)). A quiet day needs no record; a change, a failure or a
   refused send is the day's first job.
5. **Then ask Terry whether to lay out v0.7's stories**, with [the design questions
   below](#v07-the-questions-to-settle-first) and a recommendation for each, one question at a time.

## Where v0.6 ended

| What | State |
| --- | --- |
| The epic | [docs/epics/v0.6.md](epics/v0.6.md), done (D103). Four turns on 2026-12-01 and 2026-12-02, PRs #59 to #67 |
| The code | The `summary`, `alert` and `watch` crates and `notifier-lambda` (D99, D100): a watch's summary in plain text, at most once a UTC day, each watch decided on its own, and the owner's alert, never lost. `scripts/history_summary.py summary` renders its answer |
| AWS | Added: the notifier, its schedule `itinerarywatch-notifier-daily` at 10:30am UTC, SES's identity for `itinerarywatch.com` with Easy DKIM, and the history role's invoke of the notifier (D101). Policy versions `itinerarywatch-cfn-exec-2` v2 (D101) and `itinerarywatch-boundary` v2 (D102), applied by Terry |
| DNS | The three DKIM CNAME records (DNS only) and DMARC `p=none` in Cloudflare, put by Terry on 2026-12-01 |
| The table | The watch `jan-2028-caribbean`, holding both of Terry's searches with him as its one recipient, and the owner item, put by Terry from his laptop (D96). No address is in the repository |
| GitHub | `summary-run.yml` added: by hand only, for the day or a rehearsal step |
| The record | [docs/runs/v0.6-summaries.md](runs/v0.6-summaries.md): the demo's 12 runs, the refused first send and its cause, and the notifier's first scheduled run |
| The host | The architect's lease at `s` (D80); no turn lease. Only `main` is checked out once T04's dev lead is archived |

## What v0.6 taught about running the work

- **A job summary is read in Terry's Chrome** with Claude in Chrome. After a laptop reboot the
  extension may need Terry to sign in again; otherwise he pastes the summary.
- **Starting a session over Remote Control is refused**, even on Terry's own word: he types "Start
  the dev lead" from the desktop app. A card proposed on a peer's turn is not shown either.
- **A policy change is applied by Terry before its PR merges** (D47), one step a turn in Command
  Prompt, from `C:\Projects\ItineraryWatch\infra`, as on 2026-12-01 and 2026-12-02. The
  simulator, `aws iam simulate-principal-policy`, settled D102 in one call.
- **SES does not give IAM an identity's tags when it authorizes a send** (D102), and CloudFormation
  tags an SES identity again after creating it (D101): a tag condition MUST be tested against the
  real call, not only the Service Authorization Reference.
- **Gmail filed the first email under Promotions** and the next three under Primary; Terry marked
  them important. Deliverability waits for v1.0.

## v0.7: the questions to settle first

**[docs/roadmap.md](roadmap.md)'s v0.7, Accounts: the REST API on API Gateway in `us-east-2` (D13,
D40) and sign-in through Clerk (D17): invitations, password and Google login, and watches made,
changed and removed through the API.** Its demo: Terry invites a user, who signs in with a
password; another signs in with Google; each manages their own watches and sees no one else's.
**These are the calls to put to Terry**, each with a recommendation:

- **What Terry provides first** (the roadmap): Clerk's application and Google's OAuth client. Which
  Clerk instance (development or production) v0.7 uses, and where its keys live (a secret, never in
  the repository, D92).
- **How a user maps to the table.** v0.6's watch and owner items have no user: v0.7 MUST say how a
  watch is owned by a Clerk user, how the owner is marked, and how Terry's existing watch moves to
  his user without being lost or sent twice on the day it moves.
- **Recipients.** A v0.6 watch lists recipients by address; whether a v0.7 watch emails only its
  owner, or still lists others, and how an invited user's address is verified while SES is in its
  sandbox.
- **Searches.** The checker's searches are still configuration (D66). Whether a URL a user adds is
  checked from v0.7, which changes the checker's schedules, or only noted "not checked" (D96)
  until later.
- **Caching** (D83): Terry's call on caching per-user responses in the browser only, and whether a
  CDN is worth it for anything not per user.
- **The outcome of a watch whose only send failed reads `sent`** (D103): the architect's call, and
  small enough to ride along with v0.7's first turn.

## Waiting on Terry

- **Protecting `main`**, now that the public repository's plan allows it (D50, D92).
- **The stale branch `claude/e0.4-t01-s02-cleanups-wip`** on GitHub, superseded by PR #38.
- **On the host's disk, from v0.2:** old local story branches whose content is on `main`, and one
  researcher's notes file under `.claude/`. Deleting them is his call.

## Open points carried forward

- **The searches are for January 2028**: the probe's, the checker's and Terry's watch's MUST move to
  a later month before their sailings have sailed.
- **A `SCENIC` Norwegian event has not been seen** (D90): the first one SHOULD be checked against
  Norwegian's page.
- **Norwegian's cache**: no request gets a fresh copy past Akamai's, and none MAY try (D89).
- **For v1.0:** SES's production access, a custom MAIL FROM domain with its SPF record, and Terry's
  dad's address verified (D103).
