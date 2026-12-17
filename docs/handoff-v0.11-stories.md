# Handoff: lay out v0.11's stories

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-16 at about 2:00pm EST by the architect, before Terry's `/clear`**, so that a
> fresh context can lay out v0.11 "Loose ends" with Terry. It assumes you have read
> [AGENTS.md](../AGENTS.md) and the first block of [handoff-architect.md](handoff-architect.md).
> Where this file and those or [decisions.md](decisions.md) disagree, they win, and the
> disagreement is a bug to fix here.
>
> **T01 is done, 2026-12-16** (D227): the questions are settled (D218),
> [epics/v0.11.md](epics/v0.11.md) is approved (D220), the probe is done (D221), and T01's three
> stories are merged and deployed. **T02 waits for Terry's word**; "T02, when Terry says so", below,
> is what to do then. The rest of this file is history.

## T02, when Terry says so

**It is prepared, 2026-12-16** (D228): the brief is
[briefs/v0.11-T02.md](briefs/v0.11-T02.md). What is left before it starts:

1. **Done, 2026-12-16 from 5:06pm to 5:16pm EST: [setup.md](setup.md) 1.2**, which the architect
   walked with Terry. The member account is Active, its profile works, and the raise of its Lambda
   limit from 10 to 1,000 is asked for. **The times are in
   `/home/ubuntu/.cache/itinerarywatch-t02/timeline.md` on the host**, with no value of the
   account's, and MUST be given to the dev lead at its start. **One wording gap is for the dev lead
   to fix**: 1.2's example `$ManagementProfile = "management"` reads as a real profile's name, and
   pasted as it was it failed.
2. **Done, 2026-12-17: AWS raised the limit**, approved by an email Terry had by 7:51am EST, and the
   account itself then read 1000.
3. **Done, 2026-12-17 at about 7:53am EST: Terry said to start T02**, "gooooooooo!". **An architect
   session that reads this after the restart does step 4.4 once the keeper gives its go-ahead.**
4. **Done, 2026-12-17: the leases and the dev lead.** The keeper gave its go-ahead at 8:17am EST:
   T02's plan lease, size `m`, until 7:56pm EST that day, and the architect's `s` lease until 7:56am
   EST on 2026-12-18. **T02's dev lead runs from 8:19am EST**, started by Terry from the architect's
   card: "ItineraryWatch v0.11 T02 dev lead (EC2)", `local_402bdc05-ef16-4afa-bda2-03b4a4ec365c`, at
   Opus 5.5/high, checked (D94). The `v0.11-T02` milestone started with it.

5. **S01, the second walk, is done** (2026-12-17): PRs #127, #128 and #129 are merged, and the record
   is [runs/v0.11-loose-ends.md](runs/v0.11-loose-ends.md). The setup's time target was missed and
   the old guide stays (D231). T02's cap is 12 hours (D234).
6. **S02's work on the live site is done** (2026-12-17): it deploys with a Workers Editor token (run
   50162059161), and again after the old token was deleted (run 50164512915, green at 4:51pm EST).
   Its record's PR is still to merge. **The old token can no longer be rolled**: if the first deploy
   with a changed web file is refused for a permission, Terry changes the same token to Workers,
   Admin (D224).
7. **Done, 2026-12-17: S03, the cleanup, and so T02** (D235, D236). T02's dev lead is archived.
8. **Next: v0.11's demo with Terry** (D218), then v0.12. Its first two points were seen in T02; the
   third is the worktree and branch lists, which hold only `main`.

**While it runs, the architect** reviews and merges its PRs and settles S03's cleanup list. A branch
whose work is not on `main` goes to Terry.

## Start here

1. **Pull `main`, and tell the keeper in one line with `SendMessage`** that the architect is back and
   is laying out v0.11 (`local_8e090051-42dd-4388-a7c6-07d5e1447fb2`, D78). **Ask it for the text of
   epic card #114**, which holds the first four items below in full.
2. **Read D204 to D206 and D215 to D217 in [decisions.md](decisions.md)**, and "Open points" in
   [runs/v0.10-setup-in-one-command.md](runs/v0.10-setup-in-one-command.md).
3. **Settle "Questions for Terry", below, one at a time**, each with your recommendation.
4. **Write `docs/epics/v0.11.md`**, in the shape of [epics/v0.10.md](epics/v0.10.md) but as short as
   its work is: what it delivers, its demo, the rules for every story, what Terry provides, the
   stories in turns, and one `agentspace-plan` block. Caps follow D107, and every story is under 3
   hours (D20). Record the proposal as a D-number, push it, and ask Terry to approve it.
5. **Only when Terry approves it**: record that, then have the keeper put the description and the
   plan block on #114 and make the story cards in Ready For Work, as D149 did for v0.9. **No turn
   starts until Terry says so.**

**Terry wants one question or one step a turn, short.** They accept finished work on the board: have
the keeper move an epic's cards to Ready For Review, and Terry completes them (D217).

**v0.10 is closed** (D217): its cards Completed, its milestones removed, T04's dev lead archived.
**v0.12 comes after v0.11** (D215): [handoff-v0.12-stories.md](handoff-v0.12-stories.md) waits.

## What v0.11 holds

**Items 1 to 4 are agreed** (D206, card #114). **Items 5 to 7 are proposed, from the walk's record
(D216), and Terry has not approved them yet.**

1. **Clean up the host and the repository's old branches.** What was found on 2026-12-16, with
   nothing deleted:
   - **13 worktrees of finished dev leads** in `.claude/worktrees/`, 943 MB with item 1's stray
     folder, all clean and with no commit that `main` lacks. `compassionate-elion-d9b9cc` is free
     now too. **`loving-easley-9e9145` is a folder there that git does not list as a worktree.**
   - **43 local branches, `main` included; 20 are not in `main`'s history**, since PRs are squashed.
     For 16 of them a merged PR has the very same head commit. **The other four**, all from
     2026-11-29, are `where-akamai-br` (#15, merged), `verdict-demo` and `more-linters` (no PR of
     that branch's name), and `typescript-7` (#18, closed unmerged): **their content MUST be checked
     against `main` before they go.**
   - **Six old branches on GitHub**: those four, `claude/e0.4-t01-s02-cleanups-wip` (no PR of its
     name, to be checked too) and `e0.10-t04-s01-record` (#123, merged).
   - **Untracked notes**: `.claude/t02-notes/` and `.claude/briefs/` (v0.9's).
   - **`/home/ubuntu/.cache/itinerarywatch-mock/` MUST be kept**: it is v0.12's only source of the
     mock. The disk is 28% full, so this is tidiness, not need.
2. **Move the Workers token off Cloudflare's Legacy permission.** `web/README.md` keeps "Workers
   Scripts", Edit, until a deploy has passed with the newer "Workers" group. **On 2026-12-16 Terry's
   dashboard showed another project's deploy token of theirs using Workers Editor, and in use**: a
   good sign, but no proof for this app's deploy, which also writes assets and a custom domain.
   **The real instance's two tokens are Account API tokens** (D216). It also changes what the setup
   command mints (`cloudflare_tokens.py`), `docs/setup-by-hand.md` and `web/README.md`.
3. **Notice a changed `admin_email`** once the first admin exists: the saved
   `admin_set_on_existing_user` returns before Clerk's lists are read (`stage_deploy.py`, D204).
4. **Make `status` tell the truth** after the first admin's invitation is revoked or expires: it
   reads the saved `invitation_sent`, not Clerk's lists (D204).
5. **API Gateway's service-linked role, which the teardown leaves.** The architect's leaning: the
   teardown and `docs/setup.md` 5.3 say that it stays and why, and nothing deletes it. It is free, an
   account kept open MAY hold another API that uses it, and closing the account ends it.
6. **`docs/setup.md`'s gaps**:
   - 5.2: AWS keeps one `SYSTEM` backup of a deleted table with point-in-time recovery, for 35 days.
     AWS's documentation MUST be cited for it.
   - 4.1: the Account Portal is under Customization in Clerk's dashboard.
   - 1.2: lines with `<...>` placeholders cannot be pasted in PowerShell.
   - 1.7: the token is a User API token, not an Account API token, and an old one can be rolled.
   - 1.6: Clerk's already-signed-in prompt.
   - 5: check that no deploy of the fork is running first.
7. **The teardown's words**: it prints no line for the old lookup and setup tokens it deletes while
   it mints its own, so it says four where, by the code, it deleted eight; it asks for the token only
   at its eighth step; and its refusal suggests a command without `uv run` or `--domain`.

## Questions for Terry

In this order, one a turn:

1. **Do items 5 to 7 join v0.11?** The architect's leaning: yes, all three. They are small, they are
   in the same files as items 3 and 4, and the walk is fresh.
2. **Item 2, the token: will Terry make the new one and swap it in on the real instance?** It is the
   only real proof. The leaning: yes, as one short step with Terry: a new token beside the old, the
   repository secret changed, one deploy, and the old token deleted only once that deploy is green.
   If it fails, the old token is rolled and its new value set, since neither GitHub nor Cloudflare
   shows the old one again, and the Legacy permission stays.
3. **Is another walk of the setup command needed?** The leaning: no. Items 3 to 7 are proved by tests
   with fakes and `--dry-run`, and the record says what the field has not shown.
4. **The demo.** The leaning: a green deploy of the real site with the new token, the branch and
   worktree lists empty of old work, and the guide's changed lines read by Terry.

**A likely shape, for you to judge**: one turn of two or three stories, the command (3, 4, 5 and 7),
the guide (6) and the token (2), with the cleanup (1) last, since it needs no PR.

## The host

- **The architect's `s` lease runs to 12:44pm EST on 2026-12-17.** Ask the keeper to renew it before
  then if it is still needed. T04's lease is being released.
- **The host stops once nothing has run on it for an hour**, so push before any long wait on Terry.
