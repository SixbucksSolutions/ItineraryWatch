# Handoff: v0.10's last day, v0.11 parked, and v0.12's clickable mock

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-15 at about 3:30pm EST by the architect, before Terry's `/clear`**, so that a
> fresh context can work v0.12's clickable mock with Terry. It assumes you have read
> [AGENTS.md](../AGENTS.md) and the first block of [handoff-architect.md](handoff-architect.md).
> Where this file and those or [decisions.md](decisions.md) disagree, they win, and the
> disagreement is a bug to fix here.

## Start here

1. **Pull `main`.** It is at the commit that added this file, or later.
2. **Send the keeper one line with `SendMessage`** (the laptop session "ItineraryWatch Agentspace
   keeper (laptop)", D78, `local_8e090051-42dd-4388-a7c6-07d5e1447fb2`) saying the architect is back
   with fresh context and is working v0.12's mock with Terry.
3. **Read D202 to D207 in [decisions.md](decisions.md)**: the walk's calls, then v0.11 and v0.12.
4. **Read the web app as it is**: `web/src/app.css`, `web/src/App.svelte`, `web/src/pages/` and
   `web/README.md`'s sections on sign-in and the Content Security Policy.
5. **Then do "The mock: what to do first", below.**

> **Update, 2026-12-15 at about 8:35pm EST**: **Terry has chosen the look** (D213), after clicking
> through the mock, a private artifact titled "ItineraryWatch, a clickable mock" (D208 to D210).
> "The mock: what to do first", below, is done. **What is next**: the mock gains acting as another
> user (D212), which Terry clicks through; then v0.12's stories are laid out, from
> [handoff-v0.12-stories.md](handoff-v0.12-stories.md). Only "v0.10: what is left" and "v0.11" below
> are still to do.

## The mock: what Terry has said

**Terry, 2026-12-15**, in order; the words are the brief:

- The epic: "add a v0.12 which is beauticiation. Need a version where we get all modern UI/UX stuff
  taken care of. Clean transitions, no pop/flicker, CSS, using Inter font, fast web load, etc"
- Its size: "yeah this is a heavy pass to make it a good CX rather than a 1995 MySpace experiene"
- Its first step: "agreed clicakble mock", to the architect's proposal that design mockups of the
  real pages come before anything is built
- When: "create a handoff from 0.11 and a post clear prompt then we'll work the mock": **the mock
  is worked now, ahead of v0.11.** This starts the mock only. v0.12's stories, demo and cap are not
  laid out, and no story that changes the web app MAY start until Terry has clicked through the
  mock and chosen the look (D207).

Terry was asked for links or screenshots of sites whose look they like, and has sent none yet.

## The mock: what is there today

| Page | Path | What it holds |
| --- | --- | --- |
| Home | `/` | Signed out, what ItineraryWatch is and a sign-in button; signed in, the list of watches |
| New or changed watch | `/watches/new`, and a watch's Change | A title, and one search URL per cruise line |
| Watch | `/watches/{id}` | Each line's search, its last check, and its sailings as a list; Change and Remove |
| Sailing | `/sailings/{id}` | One sailing's itinerary and its history of changes; opened from the summaries |
| Settings | `/settings` | The user's own settings |
| Admin | `/admin` | Every search, which are failing, and the admins' alert settings |
| Privacy policy, and not found | `/privacy`, and any other path | Text |

- **The whole stylesheet is 30 lines**: the system font, one 40rem column, and two rules.
- **Two likely causes of what Terry calls pop and flicker, read from the code and not measured**:
  - Every link is a plain link and the page is chosen once per page load, so each click loads the
    whole app again, Clerk's built chunk of about 836KB included, though from the cache.
  - The home page draws its signed-out text until the session and the watches are read, so a
    signed-in user sees the wrong page first.
- **Limits that hold** (they bind the app, and the mock SHOULD show nothing they would forbid):
  - Fonts, styles and scripts come from the app's own origin only, with nothing inline, so Inter is
    served by the app itself.
  - The app stays a static app over the API (D13, D40).
  - **The sign-in and sign-up pages are Clerk's Account Portal**, not the app's. How far they can be
    restyled, and on which Clerk plan, is not known; it MUST be checked in Clerk's documentation
    before the mock promises a look for them.
  - Dates and times follow D67: `2026-12-15`, `5:19am`.

## The mock: what to do first

1. **Ask Terry for the look, one question at a time**, since they asked for one thing a turn: sites
   or apps they like, then light, dark or both, then phone or desktop first. "You pick" is an
   answer.
2. **Propose how it is built, and get Terry's word.** The architect's recommendation:
   - **One self-contained page with made-up data**, whose links and buttons work, holding two or
     three different looks that Terry can switch between on the same pages. Terry picks one; the
     next round refines it.
   - **The data MUST be made up**: no real watch, address, account value or sailing id (D92).
   - **A dev lead builds it, not the architect** (D118), in a session of its own at Opus/high
     (D94), from a brief under `docs/briefs/`. Its turn number, its milestone and whether it needs a
     plan lease are to settle with Terry and the keeper, since v0.12 is not laid out.
   - **How Terry opens it**: the host has no web address to give out, so the page is sent to
     Terry in the session as a file, or published as a private artifact. It MUST NOT be put on the
     live site.
3. **Record what Terry chooses as a D-number**, and only then propose laying out v0.12's stories.

## v0.10: what is left, on 2026-12-16

**The walk's state is in items 3 and 4 of [handoff-architect.md](handoff-architect.md)'s first
block.** It runs beside the mock, in its dev lead's own session; the architect's part:

- **In the morning Terry needs a new T04 plan lease from the keeper**: the present one ends at
  3:24am EST, and the scheduled check runs at about 4:00am, in Terry's AWS account.
- **The architect merges** any gap's PR, then the walk's record, with `docs/setup-by-hand.md` removed
  if both targets are met (D199), and records the walk's end as a D-number.
- **Then T04 ends**: the keeper moves #113 to Ready For Review; the dev lead is archived on Terry's
  word; `v0.10-T04` leaves `scripts/milestones.json` before the keeper's `stop`; the keeper releases
  its lease. **The `v0.10` milestone ends only when Terry accepts the epic**, #104.

## v0.11: parked, with nothing to do yet

**Update, 2026-12-16: v0.11 is next, and [handoff-v0.11-stories.md](handoff-v0.11-stories.md)
replaces this section** (D215).

**"Loose ends", epic card #114, in Backlog** (D206). It MUST NOT be laid out or started until Terry
says so. Its four items are whole in the card:

1. **Clean up the host** (was #55). Found on 2026-12-15 and not deleted: 28 local branches from
   2026-11-29, a researcher's notes file in `.claude/t02-notes/`, and 12 worktrees of finished dev
   leads under `.claude/worktrees/`, 1.2 GB there with the running T04 dev lead's. Each branch's work
   MUST be checked against `main` first. **`compassionate-elion-d9b9cc` is T04's dev lead's, and
   MUST NOT be touched while it runs.**
2. **Replace the Cloudflare Workers token's Legacy permission** (was #100), once a deploy with the
   newer one is proved.
3. **Notice a changed `admin_email`** once the first admin exists (D204).
4. **Make `status` tell the truth** after the first admin's invitation is revoked or expires (D204).

**Backlog holds epics only** (D206): a ticket for later goes into its epic card's description. It
holds #114 (v0.11), #115 (v0.12) and #32 (v1.0).

## The host and the leases

- **The architect's `s` lease runs to 3:24pm EST on 2026-12-16**; T04's ends at 3:24am EST.
- **The host stops after an hour with nothing running on it.** It did at midday on 2026-12-15, and
  cut the architect off in the middle of a merge. Push before any long wait on Terry.
- **Terry said at 3:24pm EST that they are plugged in for 7 to 8 hours.**
