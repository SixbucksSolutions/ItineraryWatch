# Handoff: lay out v0.12's stories

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-15 at about 8:35pm EST by the architect, before Terry's `/clear`**, so that a
> fresh context can lay out v0.12 "Beautification" with Terry. It assumes you have read
> [AGENTS.md](../AGENTS.md) and the first block of [handoff-architect.md](handoff-architect.md).
> Where this file and those or [decisions.md](decisions.md) disagree, they win, and the
> disagreement is a bug to fix here.
>
> **Update, 2026-12-17 at about 5:35pm EST: v0.11 is accepted and closed (D237), so this file is
> the next work.** Terry asked for it to be brought up to date before their `/clear`. **v0.12 is
> laid out with Terry; no turn starts until Terry says so.** What v0.11 left for v0.12 is items 9
> to 12 of "What v0.12 holds".
>
> **Update, 2026-12-17 at about 6:00pm EST: the questions are settled (D238) and the epic is
> proposed (D239), [docs/epics/v0.12.md](epics/v0.12.md).** What is left of "Start here" is its step
> 6: Terry's approval, then the cards. T01 is TypeScript 7.1 alone.

## Start here

1. **Pull `main`, and tell the keeper in one line with `SendMessage`** that the architect is back and
   is laying out v0.12 (`local_8e090051-42dd-4388-a7c6-07d5e1447fb2`, D78).
2. **Read D207 to D214 in [decisions.md](decisions.md)**: the epic, the mock, Terry's walk through it,
   acting as another user, and the chosen look. **Then D222 to D237**, for how v0.11 ran and what it
   left: above all D224, D230, D233, D234 and D235.
3. **Open the mock and its notes** ("The mock", below), and read the web app as it is:
   `web/README.md`, `web/src/app.css`, `web/src/App.svelte`, `web/src/router.ts` and
   `web/src/pages/`.
4. **Settle "Questions for Terry", below, one at a time.**
5. **Write `docs/epics/v0.12.md`**, in the shape of [docs/epics/v0.11.md](epics/v0.11.md): what it
   delivers, its demo, the rules for every story, the design calls, what Terry provides, the stories
   in turns, and one `agentspace-plan` block. Caps follow D107, and every story is under 3 hours
   (D20). Record the proposal as a D-number, push it, and ask Terry to approve it.
6. **Only when Terry approves it**: record that, then ask the keeper to put the description and the
   plan block on epic card #115 and to make the story cards, as D149 did for v0.9. Where the epic
   card is #115, in Backlog, and only Terry moves a card out of Backlog. **No turn starts until Terry
   says so** (D149).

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
9. **The web app stays on Svelte; Preact was weighed and not chosen** (D233). **TypeScript 7.1 is
   out**: npm's `latest` read 7.1.2 at 5:32pm EST on 2026-12-17, and `svelte-check` 4.8.1 accepts
   `^7.1.0`. **So an early story SHOULD upgrade the web app to it and add `svelte-check` to its
   checks**, before the pages are rebuilt, so that their scripts are type-checked from the start.
   Neither has been tried here; read both again when you lay the stories out.
10. **CI lints neither the workflows nor the shell scripts**, though D30 chose `actionlint` and
    `shellcheck` for them. **A small story SHOULD add it** (D235), from the job saved in
    [research/workflow-linters.md](research/workflow-linters.md).
11. **v0.12's first deploy that changes a web file is the live token's last test** (D224, the record
    in [runs/v0.11-loose-ends.md](runs/v0.11-loose-ends.md)). The live site's token holds Workers
    Editor, and no deploy with it has yet sent a changed file. **If that deploy is refused for a
    permission, Terry changes the same token to Workers Admin and it is run again**; the site stays
    up meanwhile, since the old version keeps serving. The epic SHOULD say which story's merge is
    that deploy, and its dev lead SHOULD tell the architect to watch it.
12. **Not for v0.12 unless Terry asks**: a finished teardown deleting the owner's own Cloudflare
    token (D230), and the setup's time target (D231). Both are on the roadmap's later list or in the
    record.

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

## What v0.11 taught, for v0.12's turns

- **Wait for the keeper's own GO-AHEAD before starting a dev lead** (D222). A relayed "the lease is
  ready" is not one; read the keeper's words.
- **While a turn waits on Terry, its In Progress card MUST go to Needs Terry** (D107): on
  2026-12-17 the architect missed it, and the clock ran 3.2 hours with nobody working (D234).
- **During a change to the live site, push nothing to `main`** unless it is part of that change: a
  push of the architect's made Terry wait at Cloudflare's page (D234).
- **Caps**: D107's formula under-priced T02, whose walk waited almost two hours on one run. Raise a
  cap when Terry asks or a turn will run late, and record it (D232, D234).
- **A subagent's brief MUST say**: delete scratch by exact path only (D227), and never call the EC2
  metadata service.

## The host

- **The host is size `m`** since 7:53am EST on 2026-12-17. The architect's `s` lease runs to 7:56am
  EST on 2026-12-18; ask the keeper to renew it if it is still needed, or to release it when the day
  ends. T02's plan lease was asked to be released on 2026-12-17.
- **The host holds only `main` and the main checkout** (D235): no other worktree or branch, here or
  on GitHub. `/home/ubuntu/.cache/` holds this project's mock and Clerk schema only.
- **The mock's source is on the host's disk only**, 939 files, checked at 5:32pm EST on 2026-12-17.
  The published page is its other copy. **It MUST NOT be deleted.**
