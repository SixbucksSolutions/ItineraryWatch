# Handoff: from v0.4 History to v0.5 Norwegian

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-11-30, about 3:00pm EST, by the architect that ran v0.4**, for the architect that
> starts v0.5 after Terry's `/clear` (D65), in this session or a new one. **v0.5's T01 to T03
> ran from it on 2026-11-30; from T04 on, [docs/handoff-architect.md](handoff-architect.md) is the
> one to start from, and this file is history.** It assumes you have read
> [AGENTS.md](../AGENTS.md). It is a snapshot of one epic's end; the standing handoff is
> [docs/handoff-architect.md](handoff-architect.md), and where they disagree, that file,
> AGENTS.md and `docs/decisions.md` win, and the disagreement is a bug to fix here.

## The short version

- **v0.4 History is done** (D85). Terry ran its demo himself and accepted it at about 2:35pm EST on
  2026-11-30. Epic card #26 and story card #47 are in Ready For Review; completing them is Terry's.
- **ItineraryWatch now checks Terry's Celebrity search on its own, once a UTC day**, at 10:00am UTC
  (5:00am EST), keeps every version of each sailing in DynamoDB, and records per search which
  sailings were new, changed or removed. **Its first scheduled check is due 2026-12-01 10:00am
  UTC, and Terry accepted the demo before it ran**: checking it is your first job.
- **v0.5 Norwegian is approved and its T01 is starting** (D87, on Terry's "Approve, start T01" of
  2026-11-30), in [docs/epics/v0.5.md](epics/v0.5.md): seven stories in four turns.
- **No dev lead, no turn lease and no milestone is open.** The milestone file is empty, and the
  keeper has stopped the reporter until v0.5's epic card enters In Progress (D84).
- **From 2026-12-01, the architect's session ends at each turn's close** (D80, D81): its lease is
  `s` between turns and the host is resized at each boundary. This handoff and
  `docs/handoff-architect.md` are what carry the role across.

## Start here

**Do these in order.**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then
   [docs/handoff-architect.md](handoff-architect.md), then [docs/decisions.md](decisions.md) from D1
   to the end.** D66 to D86 were all made on 2026-11-30, during v0.4, and change how the work is run.
2. **Pull `main`**: it is at `f13d6db` or later. Arm no mailbox watcher (D56).
3. **Send the keeper one line with `SendMessage`** saying you are back with fresh context. The keeper
   is the laptop session "ItineraryWatch Agentspace keeper (laptop)" (D78), whose session id the
   message that started you gives; reply to the `from` on its messages.
4. **If it is past 2026-12-01 10:00am UTC, check the schedule's first run** before anything else
   (D85). Ask Terry to run `history-show.yml` once, from
   `https://github.com/SixbucksSolutions/ItineraryWatch/actions/workflows/history-show.yml`, or
   read its last run with `gh run list --workflow history-show.yml`. You should see a second check
   of his Celebrity search, on 2026-12-01, with almost certainly no change. **Record it** in
   [docs/runs/v0.4-history.md](runs/v0.4-history.md). If the check is missing or failed, that is
   the day's first job: read the checker's outcome through `history-show.yml` and tell Terry.
5. **Then ask Terry whether he approves [docs/epics/v0.5.md](epics/v0.5.md)**, with its design calls
   ([v0.5's proposal](#v05s-proposal)) and the choices: approve and start T01, change something
   first, or not yet. Record his answer as the next decision, quoting him.

## Where v0.4 ended

| What | State |
| --- | --- |
| The epic | [docs/epics/v0.4.md](epics/v0.4.md), done (D85). Four turns, all on 2026-11-30, PRs #37 to #47 |
| The code | Crates `utc`, `history` (the comparison), `store` (DynamoDB), `checker` (one check of one search), `checker-lambda`; the rehearsal and history functions; the Celebrity adapter's canonical form of a search |
| AWS | Tables `itinerarywatch-data` (retained, deletion protection, point-in-time recovery) and `itinerarywatch-rehearsal`; functions `itinerarywatch-checker`, `-rehearsal`, `-history` and `-probe`; the checker's daily schedule; the GitHub roles `itinerarywatch-github-probe` and `itinerarywatch-github-history`. No policy change was needed. The account's Lambda limit is 1,000 |
| Workflows | `check-run.yml`, `rehearsal-run.yml` (steps 1 to 4, step 1 empties the rehearsal's table), `history-show.yml` and `probe-run.yml`, each by hand on `main` only, with retries off |
| The record | [docs/runs/v0.4-history.md](runs/v0.4-history.md): T04's 8 runs, with 1 live read of Celebrity (1 request, 2026-11-30 6:33pm UTC). Terry's own demo runs were the rehearsal, `history-show.yml` and a refused `check-run.yml` |
| The history | Terry's Celebrity search, id `3068bd77…defd4` ([docs/history-table.md](history-table.md)): one check, 2026-11-30, 6 sailings at version 1 |
| The host | The architect's `m` lease, held for 2026-11-30 only (D81); no turn lease. Only `main` is checked out; no worktree, build directory or tool is left. A 2 GiB swap file was added by agentspace's sync |

## v0.5's proposal

**[docs/epics/v0.5.md](epics/v0.5.md), proposed in D86, awaiting Terry's approval.** Its demo:
Terry sees his Norwegian search for the same trip read and stored beside his Celebrity search, and
one Norwegian sailing's days match its page on Norwegian's site.

| Turn | Stories |
| --- | --- |
| T01 | S01 research on Norwegian's days (at most 10 live requests); S02 Norwegian's search URL and canonical form; S03 D61's two Celebrity checks |
| T02 | S01 the Norwegian adapter (at most 2 live reads) |
| T03 | S01 one search per checker invocation, a schedule each, Terry's Norwegian search configured; S02 the probe on the adapter, v0.2's reader removed |
| T04 | S01 the demo's runs and record |

**The design calls Terry MAY overrule**, all the architect's (D86):

- **A Norwegian read is one search request of at most 24 itineraries, and one sailings call for
  each**, at most 25 requests, one after another; a search of more is `incomplete`.
- **The checker checks one search an invocation**, `{"search": n}`, with a schedule for each search,
  because a Norwegian read's worst case (25 requests, 750 s) and Celebrity's (150 s) do not fit one
  15-minute Lambda invocation. This changes D66's "payload ignored": the index is the only input.
- **The days come from where T01's research finds them.** Nothing held today says where Norwegian
  gives a sailing's ports and times: the sailings call carries a port-code sequence,
  `sailingEventSequence`, and dates, and v0.1 trimmed `itineraryDetails` out of its fixture. If no
  times are listed, they are absent, never guessed (D57).
- **Whether a read can get a fresh copy past Akamai's cache** is the research's to find (Norwegian's
  calls came back `HIT` and `REVALIDATE` in earlier runs).

## How the work runs now

**Settled during v0.4; each is a decision, and `docs/handoff-architect.md` says how to apply it.**

- **A turn:** ask the keeper for its lease only; on its GO-AHEAD start the dev lead, named
  `ItineraryWatch v<epic> T<nn> dev lead (EC2)` (D78); then tell the keeper, which moves the turn's
  cards to In Progress, and add the turn's milestone to `scripts/milestones.json` yourself (D82,
  D84). The app refuses `start_session` on a turn a peer's message began, so the dev lead is then
  proposed as a card for Terry to start.
- **The milestone file is the architect's** (D84): add, remove and push it, and tell the keeper with
  `SendMessage` every time. A milestone is removed from the file before the keeper's `stop`.
- **Archiving:** the architect archives each dev lead itself once its PRs are merged and it has
  cleaned up, retrying once if refused (D79), then removes its leftover worktree, which the app's
  archive leaves behind.
- **Branches:** a pushed commit is never rewritten; stories are brought up to date by merging main
  in, since auto mode refuses force-pushes (D70). The architect squash-merges and deletes the remote
  branch only.
- **Building:** each worktree builds into its own target directory, never a shared one (D73).
- **Documents:** every Markdown file passes `npm run lint:md` (D69, D77); run it before every push
  of `docs/`, and push only if it passes. The capital rule refuses a line that starts with a
  lowercase name, such as "swimcoach's".
- **Briefs:** the epic wins over a brief; a brief MUST say to run no agent beyond the plan (T01 ran
  9 against 8), to fix forward and never amend a pushed commit, and to report only PRs, questions
  and problems.

## Waiting on Terry

- **Approving v0.5** (Start here, step 5).
- **Completing cards #26 and #47.**
- **Deleting the stale branch `claude/e0.4-t01-s02-cleanups-wip`** on GitHub, superseded by PR #38.
  The T01 dev lead's attempt was refused by auto mode, so the architect did not delete it either.
- **D83, for v0.7:** caching the API's per-user responses in the browser only, `Cache-Control:
  private` until the next check, and whether a CDN is worth it for anything not per user.

## Open points carried forward

- **D53:** the account id shows in the invoking workflows' logs while the repository is private; it
  SHOULD move to an Actions secret before the repository is made public. The workflows' comments now
  say so truthfully.
- **The searches are for January 2028**: the probe's and the checker's MUST move to a later month
  before their sailings have sailed.
- **A re-run of `check-run.yml` after a search's `error`** reads the cruise line again that day,
  since no check was written; the workflow and the READMEs say so.
- **A synchronous invoke longer than about 4 minutes** may lose its connection on GitHub's runners
  (T04's reviewer, low confidence, not observed); it matters once the checker runs several searches
  in one invocation, which v0.5's design avoids.
