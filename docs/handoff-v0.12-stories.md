# Handoff: lay out v0.12's stories

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-15 at about 8:35pm EST by the architect, before Terry's `/clear`**, so that a
> fresh context can lay out v0.12 "Beautification" with Terry. It assumes you have read
> [AGENTS.md](../AGENTS.md) and the first block of [handoff-architect.md](handoff-architect.md).
> Where this file and those or [decisions.md](decisions.md) disagree, they win, and the
> disagreement is a bug to fix here.
>
> **Update, 2026-12-16 (D215): v0.12 waits for v0.11.** Terry finishes v0.10's walk, then v0.11
> "Loose ends" (card #114, D206) is laid out with them, and this file is followed after that. **An
> architect MUST NOT start "Start here" below until v0.11 is done or Terry says otherwise.**

## Start here

1. **Pull `main`, and tell the keeper in one line with `SendMessage`** that the architect is back and
   is laying out v0.12 (`local_8e090051-42dd-4388-a7c6-07d5e1447fb2`, D78).
2. **Read D207 to D213 in [decisions.md](decisions.md)**: the epic, the mock, Terry's walk through it,
   acting as another user, and the chosen look.
3. **Open the mock and its notes** ("The mock", below), and read the web app as it is:
   `web/README.md`, `web/src/app.css`, `web/src/App.svelte`, `web/src/router.ts` and
   `web/src/pages/`.
4. **Settle "Questions for Terry", below, one at a time.**
5. **Write `docs/epics/v0.12.md`**, in the shape of [docs/epics/v0.10.md](epics/v0.10.md): what it
   delivers, its demo, the rules for every story, the design calls, what Terry provides, the stories
   in turns, and one `agentspace-plan` block. Caps follow D107, and every story is under 3 hours
   (D20). Record the proposal as a D-number, push it, and ask Terry to approve it.
6. **Only when Terry approves it**: record that, then ask the keeper to put the description and the
   plan block on epic card #115 and to make the story cards, as D149 did for v0.9. Where the epic
   card goes follows Terry's answer to question 1. **No turn starts until Terry says so** (D149).

**Terry wants one question or one step a turn.** They asked for the cards to be laid out; that is
not approval to build.

## The mock

- **Terry opens it** as a private artifact on their claude.ai account, titled "ItineraryWatch, a
  clickable mock"; `list_artifacts` finds it and gives its link. Nobody else can open it.
- **Its source is on the host, uncommitted** (D208): `/home/ubuntu/.cache/itinerarywatch-mock/final/`,
  with `mock.html` (the whole page), `notes.md`, `shots/`, and three checks: `check.mjs` (sizes,
  contrast, targets and overflow), `walk.mjs` (the click-through) and `zoom.mjs`. Run each as
  `sh ../tools/run.sh <file>`. `../rulings.md` holds the tie-breaks behind it.
- **The look is chosen** (D213): what was published on 2026-12-15 as "Larger text on big screens".
- **Acting as another user (D212, D214) is in the mock**, published again at 11:21pm EST on
  2026-12-15: on Admin, "Act as someone else" is a dropdown searched by substring, with an "Act as
  this person" button; a teal bar with the person's address and Stop is on every page. Its checks
  pass. **Terry has approved it** (2026-12-15: "dropdown is perfect"), so nothing in the mock waits
  on them. The mock's privacy page still has today's words (D212).
- **To change the mock**, have a design agent at Opus/high do it. A republish needs the artifact's live
  version first, and a copy of the file in the session's own scratchpad.
- **The mock is the look's reference for the dev leads, not code to copy in**: the app is Svelte under
  a strict Content Security Policy, and the mock is one file with everything inline.

## What v0.12 holds

Each item is agreed unless it says otherwise; the split into stories is yours.

1. **The design system**: the colors, sizes, spacing and Inter, served by the app itself (D207), in
   light and dark, at WCAG AAA contrast, with nothing under 18px on a phone and the sizes D210 gives
   for a 2560-pixel window.
2. **Every page in that design**: home signed out and in, a watch, making and changing one, a sailing,
   Settings, Admin, the privacy policy and "Not found", with the loading, empty, failed and "checks
   have stopped" states the mock shows.
3. **No pop, no flicker, a fast first load** (D207). Two likely causes were read in the code, and
   neither was measured: every link loads the whole app again, Clerk's chunk of about 836KB included;
   and home draws its signed-out text before it knows the session. **Measure before and after, and give
   the epic numbers to meet.**
4. **Two facts the API does not give users today** (D209): the day each listed sailing last changed,
   and the last day a failing search was read.
5. **A third, to design**: whether the API gives a page enough to say that checks have stopped was
   not looked up.
6. **Acting as another user** (D212, D214): the API, its checks and its log line, the searchable
   dropdown on `/admin`, and the bar. **The table has no list of users**: only admins have one
   (`ADMINS`), and this project makes no scan of the users (D147's epic). A new item would be needed,
   and users from before it get one at their next login unless a story adds them.
7. **The privacy policy** (D212): that admins can act as you. It MUST ship with the feature or before
   it, with its effective date changed.
8. **The daily emails are not in the mock.** Whether they get the new look is question 3.

## Questions for Terry

In this order, one a turn, each with your recommendation:

1. **Answered: v0.11 goes first** (D215).
2. **What ends acting as another user, besides the bar's button and signing out?** The architect's
   leaning: closing the tab, so that a new visit always starts as Terry.
3. **Do the daily emails get the new look in v0.12, or stay as they are?**
4. **Clerk's sign-in pages**: what its dashboard offers to change, read with Terry in the dashboard,
   since Clerk's documentation does not list it (D208).
5. **The demo.** The architect's leaning: Terry opens the real app on a 27-inch 1440p screen, goes
   from home to a changed sailing and back, and acts as a second user to add a watch.

## Beside it: v0.10's end, on 2026-12-16

Unchanged from [handoff-v0.10-to-v0.12.md](handoff-v0.10-to-v0.12.md), "v0.10: what is left":

- **T04's plan lease runs to 12:44am EST on 2026-12-17**, taken at about 12:45pm on 2026-12-16.
- **The scheduled check is at about 4:00am EST**, looked at about 5:00am, then the teardown and the
  walk's record, in the dev lead's own session (`local_4cb158aa-4b4a-4604-9378-e92161bb8f29`).
- **The architect merges and records** as that section says. T04 and v0.10 end only on Terry's word.

**v0.11 is laid out next, once the walk is done** (D215).

## The host

- **The host is up again since about 12:45pm EST on 2026-12-16.** The architect's `s` lease runs to
  12:44pm EST on 2026-12-17; ask the keeper to renew it before then if it is still needed.
- **The mock's source is on the host's disk only.** The published page is its other copy.
