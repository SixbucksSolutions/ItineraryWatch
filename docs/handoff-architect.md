# Handoff: to the architect, between epics

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-11-29 by ItineraryWatch's first architect on the host, and kept up to date by each
> architect since; last on 2027-01-01 at about 7:10am EST, for agentspace v1.25's lease terms
> (D271).** One architect session works a full day (D64), and Terry runs
> `/clear` on it between epics (D65), so this file is how the architect starts each epic, in the
> same session or a new one. It assumes you have read [AGENTS.md](../AGENTS.md). Where this file
> and AGENTS.md or `docs/decisions.md` disagree, those win, and the disagreement is a bug to fix
> here.

## Start here

**First, if you are an architect session started after 7:30pm EST on 2026-12-27**, do this before
anything below, which is history. **Every earlier session of this project is closed and MUST NOT be
resumed**: the old architect, `local_35f9ce8b-59dc-4dfa-9420-c4f19890aae8`, and T04's dev lead,
`local_6a683848-3b36-4c1e-9236-7c33ecb8248f`, never open again.

1. **The repository moved on 2026-12-27**, on Terry's word to the keeper ("Yes, move it"), from
   `/home/ubuntu/ItineraryWatch` to the host's data disk, at
   `/data/itinerarywatch-git-repo/ItineraryWatch`. **Done**: AGENTS.md has the new path (a5d728c) and
   v1.25's lease lines (D271). **A release that does not name the disk
   (`--retain-data-dir itinerarywatch-git-repo`), or a lease that expires, deletes the repository's
   disk for good.** The host was made anew that night, so nothing of the old boot disk is left but
   what is in `/data/itinerarywatch-git-repo/from-old-home/`: the mock's source and the Clerk schema.
   **The mock's tools moved with it**, while `web/scripts/look-check.ts` and `measure-session.ts`
   still name `/home/ubuntu/.cache/itinerarywatch-mock/tools`: S02's dev lead MUST settle that before
   it runs either.
2. **v0.12 is in its last turn, T04** (D268, brief [docs/briefs/v0.12-T04.md](briefs/v0.12-T04.md)),
   and its epic card #115 stays In Progress until Terry accepts the demo.
   - **E0.12-T04-S01, card #134: done.** Merged as PR #145 (d775880), deployed green (D269); the
     card is in Ready For Review. A watch's page reached from home loads in about 0.82s warm,
     against T03's 1.13s and the 1.0s target.
   - **E0.12-T04-S02, card #136: unfinished, the card In Progress.** It is draft PR #146, branch
     `e0.12-t04-s02` at `90cbdc5`, pushed to GitHub. Its after numbers meet every target (D270);
     the look check now draws loading, failed, empty, error and Clerk-unavailable states; the
     architect's two look-check calls are committed (`d7f9abe`, the `h1` exemption for a loading
     state whose heading is not known; `4d780e6`, the form's "Try again" under its note).
     **What is left, also in #146's description**: run `npm run check` and `npm run lint:md` on the
     last three commits (the last green run was `afdd26d`); show the new `h1` plant failing on a
     loaded page; rerun the full look check across every state; measure the two form pages with
     `measure.ts --pages` (5 runs, 3 widths, cold and warm) and put their rows in
     `docs/runs/v0.12-beautification.md`; write D270's two look-check calls into that record and
     `web/README.md`; and the Opus/high reviewer's second look at everything from `0d44ab2` on.
     Two gaps stay stated, not fixed: the 10-second session check has no planted fault, and
     Settings' "You were not signed out" is not drawn.
3. **To finish T04**: the keeper takes T04's plan lease (AGENTS.md's "A turn", with `--board
   0f5ee483-43ae-4600-ab80-bc54f28f87ed --epic 115 --turn T04`) and sends its own GO-AHEAD
   (D222). **Start a new T04 dev lead** from the brief, with its "started you" line naming your
   own session id, told that S02 resumes from #146 and its branch, not from scratch, and that
   S01 is done. Check it is Opus/high (AGENTS.md's "Models by role"). The old worktree,
   `.claude/worktrees/competent-babbage-6d7fed`, came along with the move, with nothing uncommitted
   on 2027-01-01; its scratch did not. The branch on GitHub is the record, so the new dev lead MUST
   check it out fresh.
4. **Milestones**: `v0.12-T04` stays in `scripts/milestones.json` (cap 4.5 hours from
   2026-12-18 6:37pm EST, about 3.4 used, so a new dev lead may need it raised: ask Terry);
   `v0.12`'s cap is 20.5. Tell the keeper about every change to that file (D84).
5. **Once #146 merges and its deploy is green, T04 is done**: ask Terry before archiving its dev
   lead, take `v0.12-T04` out of the milestone file, and have the keeper stop it. **Then the demo**
   (the epic's "The demo"), on Terry's 27-inch screen, light and dark; acting as his second
   account; and the before and after numbers from the record.
6. **D268 to D270 hold**: T04 is two stories; the watch route's `changes` (D269); Inter whole, the
   `h1` exemption and the form's button (D270). **Open for after v0.12**: running the watch route's
   per-listing reads at once (D269); a cut Inter, or dropping its preload, if Terry wants Inter on a
   first visit (D270).
7. **Leases**: on 2027-01-01 the keeper holds one, size `s` with 8 GiB, which ends at 6:57am EST on
   2027-01-02 unless it is renewed.

**First, if you are an architect session started or cleared after 10:00pm EST on 2026-12-18**, do
this before anything below, which is history:

1. **Terry stopped work for the night at about 10:00pm EST, mid-T04**, and the host was stopped.
   T03 is done and closed (D267). Terry released T03's lease at 6:05pm.
2. **T04 is two stories** (D268, brief [docs/briefs/v0.12-T04.md](briefs/v0.12-T04.md)), its dev
   lead "ItineraryWatch v0.12 T04 dev lead (EC2)", `local_6a683848-3b36-4c1e-9236-7c33ecb8248f`,
   started at 6:37pm EST, Opus/high, and **not archived**: resume it by message.
   - **S01, card #134: merged** as PR #145 (d775880), deployed green (D269). A watch's page from
     home loads in about 0.82s warm. #134 is in Ready For Review.
   - **S02, card #136: draft PR #146**, branch `e0.12-t04-s02` at `90cbdc5`, pushed. Measured with
     every target met (D270). What is left, in its description: confirm `npm run check` and
     `lint:md` on the last three commits and show the new `h1` plant failing on a loaded page;
     rerun the full look check; measure the two form pages (`measure.ts --pages`); write D270's two
     look-check calls into the record and `web/README.md`; the reviewer's second look from
     `0d44ab2`. Its worktree and scratch are on the host's disk.
3. **`v0.12-T04` still reports** (cap 4.5 hours from 6:37pm EST, about 3.4 used); `v0.12`'s cap is
   20.5. **On resume**: the keeper takes T04's plan lease again (`--turn T04`), sends its own
   GO-AHEAD (D222), then the architect messages the dev lead to finish S02. Once #146 merges and
   deploys, T04 is done; then Terry's word to archive and stop, and **the demo** (the epic's "The
   demo").
4. **Open for after v0.12**: running the watch route's per-listing reads at once (D269); a cut Inter,
   or dropping its preload, if Terry wants Inter on a first visit (D270).

**First, if you are an architect session started or cleared after 10:15pm EST on 2026-12-17**, do
this before anything below, which is history:

1. **Pull `main`, then read [AGENTS.md](../AGENTS.md), this block, [docs/epics/v0.12.md](epics/v0.12.md)
   and D238 to D255 in [docs/decisions.md](decisions.md).** v0.12 is approved (D240) and its
   milestone `v0.12` still reports; its epic card stays In Progress until Terry accepts its demo.
2. **T01 and T02 are done and closed** (D245, D255): every story merged and deployed, cards #123 to
   #128 in Ready For Review, both dev leads archived, both turn milestones stopped, and no
   T02 branch, worktree or build directory left. **The site now serves the design system** (ff3cc34):
   tokens, Inter 4.1 from the app itself, the shell and the look check. The pages themselves are
   not yet rebuilt.
3. **T03, the pages: Terry said "Start T03" on 2026-12-18 at about 9:30am EST.** Its brief,
   [docs/briefs/v0.12-T03.md](briefs/v0.12-T03.md), is written (D256), and the keeper is taking
   its `m` plan lease, which restarts the host. **On resume: wait for the keeper's own GO-AHEAD
   (D222), start the dev lead with the brief, check it is Opus/high, then add `v0.12-T03` to
   `scripts/milestones.json` (cap 4.5, tickets 129 to 133) and have the keeper move #129 to #133
   to In Progress.** S05 waits on Terry's approval of the privacy words in the brief. What T02 left
   for it:
   - **D250**: "Sign out" moves from the header to Settings in T03-S04; the look check's
     exemptions, listed page by page in PR #138, are turned on as each page is rebuilt; the
     privacy policy's long addresses are made breakable in CSS, never by changing its words.
   - **D251 and D247**: the pages read `changeDays`, `lastChangeDay`, `lastReadDay`,
     `lastCheckDay` and `checksStopped`; "in the last 7 days" is today and the six UTC days
     before it.
   - **D252**: the API's acting is live; T03-S05 builds the web app's side, and **Terry MUST
     approve the privacy wording before T03-S05 starts** (the epic's "What Terry provides"). His
     second, non-admin account is listed by `GET /admin/users` once it next signs in.
   - **D253**: the warm 1.0s load target has about 0.2s to spare once a page draws nothing until
     its session is known; the baseline is in `docs/runs/v0.12-beautification.md`.
4. **For T04**: D253's font-swap gap (the measuring tool cannot see one), and D250's question of
   subsetting Inter, 352,240 bytes, from the numbers.
5. **On the board**: card #135, in Backlog, is the history bug D251 found; which epic takes it is
   Terry's call. D254's Cloudflare connector is removed, and D116 holds again.

**First, if you are an architect session started or cleared after 12:50pm EST on 2026-12-16**: the
order is v0.10, then v0.11, then v0.12 (D215).

1. **v0.10 is accepted and closed** (D216, D217). Nothing of it is left to do.
2. **v0.11 is accepted and closed** (D237). Nothing of it is left to do.
3. **Next: lay out v0.12's stories with Terry**, following the block below.

**If you were an architect session started or cleared after 8:35pm EST on 2026-12-15**: pull
`main`, read [AGENTS.md](../AGENTS.md), this block and the next, then
[docs/handoff-v0.12-stories.md](handoff-v0.12-stories.md), and follow its "Start here": **lay out
v0.12's stories with Terry.** The mock's look is chosen (D213). The next block's items 2 to 4 still
say where v0.10's walk stands; its item 1 is done.

**If you were an architect session started or cleared after 3:30pm EST on 2026-12-15**, this was
first; everything below it is history:

1. **Pull `main`, then read [AGENTS.md](../AGENTS.md), this block, and
   [docs/handoff-v0.10-to-v0.12.md](handoff-v0.10-to-v0.12.md)**, which says what to do first: **the
   clickable mock of v0.12, with Terry.** v0.10's walk finishes beside it on 2026-12-16, and v0.11
   is parked. For the walk, read [docs/epics/v0.10.md](epics/v0.10.md) and D161 to D205 in
   [docs/decisions.md](decisions.md).
2. **Where it stands**: T01 to T03 are over (D178, D189, D201). Every story but the walk is merged
   and deployed, its card in Ready For Review; v0.9's demo is met in full, step 6 on 2026-12-14
   (`docs/runs/v0.9-owner-and-self-hosting.md`). T03 is closed: its dev
   lead is archived and its milestone stopped.
3. **T04, the walk (card #113): `setup` finished, exit 0, at about 6:50pm EST on 2026-12-14**, in
   three runs (an exit 4 on Clerk's certificates after its 20-minute wait, an exit 5 at SES's link
   as designed, then `ses` and `deploy` to the end), and the deploy was green. Its dev lead is
   "ItineraryWatch v0.10 T04 dev lead (EC2)", `local_4cb158aa-4b4a-4604-9378-e92161bb8f29`, from
   [docs/briefs/v0.10-T04.md](briefs/v0.10-T04.md); Terry talks to it in its own session. **Two
   gaps so far, both merged**: #120 (D203), and #121 (D204, 20e5689), since the invitation could
   not be accepted at step 26 on 2026-12-15. **Two points from #121's review are in v0.11's epic
   card, #114** (D206): a changed `admin_email` is not noticed once the first admin exists, and
   `status` reports `deploy` as done after the invitation is revoked or expires. **On 2026-12-15
   every pass check but one passed**: the password sign-in, an admin from the first sign-in, and a
   watch checked at once, at 12:07pm EST. **Still to come**: the first scheduled check, about
   4:00am EST on 2026-12-16, looked at about 5:00am, then `teardown --delete-data` and the record.
   The throwaway instance is live in his accounts until then. **Gap 3 is merged** (PR #122,
   08c6bae, D205): the command deletes its own expired tokens. **Before the teardown, Terry MUST
   sync the fork and pull the clone to hold it, and make a new create-tokens token**; the two
   expired `itinerarywatch-` tokens are left in place on purpose, for the teardown to remove.
4. **On resume**: Terry has the keeper take the leases and resumes the dev lead's session, which
   keeps its timeline at `/home/ubuntu/.cache/itinerarywatch-t04-walk/timeline.md` on the host,
   uncommitted. Check the dev lead's model and effort again (`claude-opus-*`, `high`): this
   session was on Fable 5.2 when it started it, and raised it. `v0.10-T04` stays in
   `scripts/milestones.json` (ticket 113, cap 3 hours). The architect reviews each gap's PR and
   the record's, and records each gap's call as a D-number.

**First, if you are an architect session started after 11:30pm EST on 2026-12-13**, do this
before anything below, which is history:

1. **Read [AGENTS.md](../AGENTS.md), [docs/epics/v0.10.md](epics/v0.10.md), D161 to D199 in
   [docs/decisions.md](decisions.md), and [docs/briefs/v0.10-T03.md](briefs/v0.10-T03.md).** Pull
   `main` first.
2. **Where it stands**: T03's S01 to S03 are merged and deployed: #116 (card #111), #117 (#112)
   and #118 (#102), their calls D190 to D199. Cards #111 and #112 are in Ready For Review; ask the
   keeper to move #102 there once #118's deploy is green, if that is not done. **The command is
   whole on `main`**: `docs/setup.md` is the new guide and `docs/setup-by-hand.md` the old one, kept
   until T04's walk (D161, D199). T03's dev lead, "ItineraryWatch v0.10 T03 dev lead (EC2)",
   `local_64e14614-45eb-4119-a401-56cbad53c65b`, has stopped with only S04 left. T03's `m` lease
   runs to 8:20am EST on 2026-12-14, and the architect's `s` lease to 4:18pm EST: **ask the keeper
   to renew T03's lease before 8:20am** if S04 has not finished.
3. **E0.10-T01-S04 (card #103) waits on the 2026-12-14 alert**: about 5:00 to 5:15am EST, no later
   than 7:00am, subject "ItineraryWatch: 1 search alert on 2026-12-14", "Celebrity: started
   failing.", reason `empty_unconfirmed`. When Terry says it arrived, record it in step 6 of
   `docs/runs/v0.9-owner-and-self-hosting.md` (D164's cause proved), have him remove the throwaway
   watch `5f96c854`, tell the dev lead S04 may start, add 103 to `v0.10-T03`'s tickets in
   `scripts/milestones.json`, push it, and tell the keeper to move #103 to In Progress.
4. **When S04 is merged and deployed, T03 ends**: record it in a D-number, archive the dev lead on
   Terry's word, remove `v0.10-T03` from `scripts/milestones.json` before the keeper's `stop`, and
   have the keeper release T03's lease. T04 is the walk with Terry (card #113); D199 (4) adds a step
   to its plan.

**First, if you are the architect session the keeper started after the host's restart on
2026-12-13** (the keeper released the architect's `s` lease for T01's `m` plan lease, D80), **do
this before the numbered steps, which are history from here to step 7**:

1. **Read [AGENTS.md](../AGENTS.md), [docs/epics/v0.10.md](epics/v0.10.md), D161 to D174 in
   [docs/decisions.md](decisions.md), and [docs/briefs/v0.10-T01.md](briefs/v0.10-T01.md).**
   Pull `main` first.
2. **Where it stands, at about 4:15pm EST on 2026-12-13**: v0.9 is accepted (D174), its cards
   Completed and its milestone stopped. **v0.10 is approved** (D173): epic card #104 In Progress;
   stories in Ready For Work, T01-S01 #105, T01-S02 #101, T01-S03 #106, T01-S04 #103, T02-S01 #107,
   T02-S02 #108, T02-S03 #109, T02-S04 #110, T03-S01 #111, T03-S02 #112, T03-S03 #102, T04-S01
   #113. The `v0.10` milestone is in `scripts/milestones.json` (cap 19.75 hours). **Terry said
   "have an EC2 dev lead work"**, so T01 starts as soon as its lease is ready.
3. **Ask the keeper, "ItineraryWatch Agentspace keeper (laptop)", with `SendMessage`, whether
   T01's plan lease is `ready`**, and wait for its "GO-AHEAD".
4. **Start T01's dev lead**: `start_session`, `fresh`, its own worktree, titled "ItineraryWatch
   v0.10 T01 dev lead (EC2)" (D78), its `prompt` the brief's text below its line, and its
   `background` the epic's first paragraph of "What it delivers". **If the app refuses because a
   peer's message began the turn**, propose it as a card (`own_initiative`) with the same brief and
   ask Terry to start it, or to say "start".
5. **Check its model and effort with `get_session`** (D94): `claude-opus-*` and `high`; raise them
   if not, and check again.
6. **Add `v0.10-T01` to `scripts/milestones.json`**: tickets 105, 101 and 106 (and 103 once S04
   starts), cap 3.75 hours, start the time it started; push it, **and tell the keeper**, which moves
   those cards to In Progress (D82, D84).
7. **E0.10-T01-S04 (#103) waits on v0.9's step 6**: the admins' alert of 2026-12-14, about 5:00 to
   5:15am EST. When Terry says it arrived, record it in step 6 of
   `docs/runs/v0.9-owner-and-self-hosting.md` (D164's cause proved), have him remove the throwaway
   watch `5f96c854`, and tell the dev lead S04 may start.
8. **Done: S02's policy is applied.** On 2026-12-13 Terry deleted `itinerarywatch-cfn-exec-2`'s
   v1, #109 merged as e8186fa, and he created v6 from the repository's file and set it as the
   default. His instance's region and qualifier are the file's own, `us-east-2` and `itinwatch`, so
   no copy was needed. **The policy is at IAM's five again (v2 to v6)**: the next change to it MUST
   delete v2 first. His laptop has no `itinerarywatch-instance.json`; his instance's values are
   the repository's variable only.

**The numbered steps as they stood before the restart:**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then [docs/decisions.md](decisions.md) from D1
   to the end**, and, between epics, the latest epic's handoff ([Next](#next)). The decisions are
   the design; this file is how the work is run, and where it stands.
2. **Arm no mailbox watcher** (D56): the webdis mailboxes are retired for agents. **The keeper and
   agentspace's architect are reached with `SendMessage`.** The keeper, the laptop session
   "ItineraryWatch Agentspace keeper (laptop)" (D78), starts each architect session and can message
   it by session id; reply to the `from` on its messages. If `ListAgents` does not show the keeper
   when you need to start a conversation, tell Terry, and MUST NOT fall back to the mailboxes.
3. **Pull `main`**: it is at the commit that brought this file up to date, or later. Nothing was
   left unpushed on the host on 2026-12-05.
4. **Send the keeper one line with `SendMessage`** saying the architect has started, or, after a
   `/clear`, that it is back with fresh context.
5. **v0.7 and v0.8 are accepted** (D130, D146). **v0.9 is approved** (D147 to D149) and **its T01
   is done** (D150, D151): PRs #100, #98, #99 and #97 merged by 5:40am EST on 2026-12-07, each
   deploy green. [docs/epics/v0.9.md](epics/v0.9.md); epic card #31 In Progress; T01's cards #89
   to #92 in Ready For Review; T02's to T05's, #93 to #99, in Ready For Work. The `v0.9` milestone
   runs (cap 28.25 hours, D151). T01's dev lead is archived and `v0.9-T01` removed. Do not lay
   v0.9 out again.
6. **Check the first summary that carries sailing links** (D144, 2; step g of
   [docs/handoff-v0.8-to-v0.9.md](handoff-v0.8-to-v0.9.md)), from any day's notifier run from
   2026-12-07, when Terry has one: **each link is an id link, `/sailings/<uuid>`**,
   and opens its sailing's page. Its outcome is added to step g of `docs/runs/v0.8-web-app.md`.
7. **T02 is done** (D152 to D156): PRs #101 (S03, 1c835e9), #102 (S01, e899316) and #103 (S02,
   914e2c9) merged by 10:55am EST on 2026-12-07, the last deploy green at 11:03am. Cards #93 to
   #95 in Ready For Review. Its dev lead is archived and `v0.9-T02` removed from
   `scripts/milestones.json`. Terry is an admin (D154), and from #103's deploy the notifier alerts
   the admins and no longer reads `OWNER`, `META`, which Terry deleted (D156).
   **T03 is done** (D157, D158): PRs #104 (`/admin` on the web, f09dacd) and #105 (the setup
   guide, 17fe301) merged by 4:07pm EST on 2026-12-07, the last deploy green at 4:23pm. Cards #96
   and #97 in Ready For Review; its dev lead archived and `v0.9-T03` removed.
   **T04 is done** (Terry's "Start T04" at about 8:26am EST on 2026-12-12): demo part 1, steps 1 to
   5, walked with Terry from 8:36 to 8:44am EST, all matching the code, and recorded in
   `docs/runs/v0.9-owner-and-self-hosting.md` (PR #107, cedf38e, merged 8:58am, deployed green
   9:07am). Card #98 is in Ready For Review; its dev lead is archived and `v0.9-T04` removed. **Demo
   step 6 is the architect's to finish with Terry, now on 2026-12-14** (D164): the 2026-12-13 alert
   was decided and SES refused it, since Terry's sign-in address, lowercase, was not verified as
   written; he verified it at about 3:00pm EST on 2026-12-13. Expect the admins' alert about 5:00 to
   5:15am EST on 2026-12-14, no later than 7:00am, with the subject `ItineraryWatch: 1 search alert
   on 2026-12-14`, "Celebrity: started failing." and the reason `empty_unconfirmed`; then Terry
   removes the throwaway watch `5f96c854` (a January 2031 Celebrity search), `/admin` lists only his
   two real searches, and the outcome, with D164's cause, is added to the record's step 6. Card #98
   stays in Ready For Review until then. **The host will have stopped overnight**, so the keeper
   makes a new lease first. If it fails again, the notifier's log and the admins' day item (`OWNER`,
   `DAY#<day>`, `result.sends[].error`) say why, as they did on 2026-12-13. **T05 is done** (D160 to
   D163): Terry set up a fresh instance from `docs/setup.md` in new accounts on 2026-12-12, from
   9:24am to 9:05pm EST, met all five pass criteria and tore it down; PR #108 (the guide's fixes and
   the record's part 2, 714c8bd) merged at 9:32pm EST, deployed green. Card #99 is in Ready For
   Review; its dev lead is archived and `v0.9-T05` removed. **Terry's verdict is D161**: setup MUST
   be close to one values file and one command, **the next epic, for the architect to propose** from
   the record's inventory of hand steps. **Cards from T05, in Backlog**: #100 (the Workers token's
   Legacy permission), #101 (D162, the execution policy's `lambda:GetEventSourceMapping` read) and
   #102 (the workflow messages, D158 gap (b)). **Still to put to Terry**: a card for a configurable
   Worker name, since `itinerarywatch-web` is fixed and so one Cloudflare account holds one
   instance.

## How the work is run

**These are practices this project settled into on 2026-11-29. Each one that is a rule is also a
decision or in AGENTS.md; this list says where.**

- **Terry decides, one question at a time.** Ask one question, with a recommendation and the
  choices. Record each of his calls as the next D-number, quoting him, in the same push as the
  change it makes. A changed decision is marked "(replaced by Dn)" and kept, never deleted.
- **Walking Terry through anything on his machine: one step per turn**, each with the exact
  command, what to expect, and one question about what it printed. He asked for "baby steps".
- **Turns.** For each turn: ask the keeper, with `SendMessage` (D56), for its lease, wait for its
  "GO-AHEAD", then start the dev lead with `start_session` (`fresh`, its own worktree) and a full
  brief. **Only once the dev lead is running, tell the keeper**, which then adds the turn's
  milestone and moves its cards to In Progress (D82). The app refuses to start a session while
  Terry is on Remote Control; ask him to say "start" from the desktop app.
- **A dev lead's brief MUST say**: read AGENTS.md, the decisions and the epic first; the stories and
  their cards; **run each story's subagents exactly as the plan block names them, strictly in its
  `after` order** (v0.1's T03 ran 7 agents against a plan of 4); under 3 hours a story; one branch
  and one PR per story; no credential on the host (D43, D45); its own Cargo target dir per worktree
  (D73); no secret, account id or host address in anything; it cannot write the board; times as
  `h:mmam`.
- **A dev lead's edit tools are fenced to its own worktree** (v0.3 T01, 2026-11-30): its subagents
  could not edit the story worktrees it made beside it, and one wrote a file with a shell heredoc
  instead. **A brief MUST say to work each story on a branch in the dev lead's own worktree**, one
  story at a time there, or in worktrees made inside it, and **MUST say that a subagent refused a
  tool MUST NOT go around it**, but hands its fix to the dev lead.
- **Milestone caps (D107):** a turn's is its budget plus 50%; an epic's, its turns' caps plus an
  hour for each "What Terry provides" row and one for the demo. When a turn is blocked from
  outside, tell the keeper to move its In Progress cards out until it resumes.
- **Checking a dev lead's model (D94):** once it is running, `get_session` MUST show
  `claude-opus-*` and effort `high`; raise it with `set_session_model` and `set_session_effort` if
  not, then check again, and only then add the turn's milestone. If the app refuses, ask Terry.
- **Naming a dev lead (D78):** its `start_session` title MUST be
  `ItineraryWatch v<epic> T<nn> dev lead (EC2)`, such as "ItineraryWatch v0.4 T02 dev lead (EC2)".
- **Starting a dev lead:** the app refuses `start_session` on a turn that a peer's message began,
  such as the keeper's GO-AHEAD. Propose it then (`own_initiative`, with the full brief), and Terry
  starts it from the card; or keep the turn Terry's own words began busy until the GO-AHEAD lands.
- **Archiving a dev lead (D60, D79):** archive it yourself as soon as its turn's PRs are merged and
  it has cleaned up, then tell the keeper so it stops the turn's milestone. Never ask Terry to; if
  the app refuses, retry once, then send the keeper the exact refusal.
- **The architect changes `scripts/milestones.json`** (D84, AGENTS.md's "Releases and turns in an
  agentspace project"): add a turn's milestone once its dev lead is running, remove it when the dev
  lead is archived and before the keeper's `stop`, and the epic's when its card leaves In Progress.
  Push each change, and tell the keeper with `SendMessage` every time; it runs the reporter.
- **Demos:** walk Terry through them one step per turn, each with what to click or run, what he
  should see, and one question (v0.3's demo, D62).
- **Merging.** Review each PR's diff yourself, wait for CI with `gh pr checks <n> --watch`, then
  `gh pr merge <n> --squash --subject "<story> <title> (#n)"` **without `--delete-branch`**, which
  deletes the local branch and has removed a live dev lead's worktree; delete only the remote branch
  with `gh api -X DELETE repos/SixbucksSolutions/ItineraryWatch/git/refs/heads/<branch>`. After each
  merge, ask the keeper to move the story's card to Ready For Review with a comment (Bot cannot go
  straight from Ready For Work to Ready For Review, nor into Completed: Terry completes cards).
- **A turn ends** when all its PRs are merged: tell the keeper, which tells agentspace, waits for its
  record and releases the turn's lease; and archive the dev lead as soon as the turn's PRs are
  merged and its cleanup is done, without waiting for the lease (D60); tell the keeper so it
  stops the turn's milestone (D31), and remove the turn's worktrees and scratch once
  `git status` shows nothing uncommitted.
- **Review checks that have mattered:** a PR's branch is behind `main` (a rebase can silently drop
  decisions; check `git diff --stat main FETCH_HEAD -- docs`); IAM statements reaching resources
  outside ItineraryWatch in the shared account (D46, D47); a reader that counts a 200 as a read
  (D9); a market not checked (D33); a request that could loop or retry against a cruise line.
- **Disk:** agentspace grows the root past 80%. Rust `target/` dirs grew fastest; each worktree
  builds into its own, deleted once its story merges (D73), since a shared one mixed worktrees'
  sources.

## Where it stands

**As of 2026-12-06, about 9:10pm EST, with v0.8 accepted and v0.9 not laid out**; v0.8's end is
in [docs/handoff-v0.8-to-v0.9.md](handoff-v0.8-to-v0.9.md), "Where v0.8 ended".
**Earlier, as of 2026-12-05, about 6:30pm EST, with v0.7's turns done.** The AWS row below is
v0.6's: v0.7's changes to it are in [docs/handoff-v0.7-to-v0.8.md](handoff-v0.7-to-v0.8.md),
"Where v0.7 ended".
If a line here is stale, `docs/decisions.md` and `git log` are right.

| What | State |
| --- | --- |
| The design | D1 to D103. The repository is public, under the MIT License (D92). On AWS in `us-east-2`, Rust on Lambda, DynamoDB, CDK in Python, Cloudflare for DNS and the frontend, Clerk, SES |
| v0.1 | Aborted in T04 (D36). Its research and runs are in `docs/research/` and `docs/runs/`, and its Worker and secrets are gone |
| The roadmap | v0.2 to v1.0, approved (D42), in [docs/roadmap.md](roadmap.md) |
| v0.2 Reach on AWS | Epic card #15, [docs/epics/v0.2.md](epics/v0.2.md). T01 (#16, #17), T02 (#19, #20, #24) and T03 (#21, #22, #18) merged: the Rust workspace and CDK app, the client check, v0.1's teardown, the scoped policies, both readers (D50) and the deploy workflow. The first deploy through OIDC is green (run 46319824367, 2026-11-29), with an empty application stack. T04 (#23) merged on 2026-11-30 (PRs #28 to #30): the probe, its role (D51) and the AWS verdict, `docs/reach.md`. **Done (D55)**: Terry ran the probe himself on 2026-11-30 (run 5) and accepted the verdict; the keeper moves #15 to Ready For Review and stops the `v0.2` milestone, and completing #15 is Terry's |
| v0.3 Celebrity | Epic card #25, [docs/epics/v0.3.md](epics/v0.3.md) (D57 to D59). T01 (#33, #34, #37; PRs #31 to #33): the research on Celebrity's days, the `sailing` crate, and days with several stops (D59). T02 (#35; PR #34): the Celebrity adapter (D61). T03 (#36; PRs #35, #36): the probe runs the adapter, and two runs are recorded in `docs/runs/v0.3-celebrity.md`, the Eclipse sailing matching its page on all 13 days. **Done (D62)**: Terry ran the probe himself (run 17) and checked the Eclipse sailing and the Panama Canal day; the keeper moves #25 to Ready For Review and stops `v0.3`, and completing #25 and #36 is Terry's. The architect's lease is kept (D63) |
| v0.4 History | Epic card #26, [docs/epics/v0.4.md](epics/v0.4.md) (D66 to D69). T01 (#38 to #42; PRs #37 to #41): the `history` crate (D75, D76), v0.3's cleanups, the tables `itinerarywatch-data` and `itinerarywatch-rehearsal`, the rehearsal's recorded responses, and the Markdown checks (D69, D77). T02 (#43, #44; PRs #42, #43): the `checker` library with each search's id, and the `store` crate over DynamoDB. T03 (#45, #46; PRs #44, #45): `itinerarywatch-checker` with its daily schedule at 10:00 UTC, and the rehearsal and history functions with `rehearsal-run.yml` and `history-show.yml`. T04 (#47; PRs #46, #47): `check-run.yml` and the run record, `docs/runs/v0.4-history.md`. **Done (D85)**: Terry ran the rehearsal's four steps, `history-show.yml` and `check-run.yml` himself and accepted the demo; the keeper moves #26 to Ready For Review and stops `v0.4`, and completing #26 and #47 is Terry's. The schedule's first check is due 2026-12-01 10:00am UTC |
| v0.5 Norwegian | Epic card #27, [docs/epics/v0.5.md](epics/v0.5.md), approved (D87). **Done (D95)**: Terry walked through the demo on 2026-12-01 and accepted it; the keeper moves #27 to Ready For Review and stops `v0.5`, and completing #27 and #48 to #54 is Terry's. T01 (#48 to #50; PRs #48 to #50): Celebrity's two checks (D88), Norwegian's search URL and canonical form, and the research on Norwegian's days, `docs/research/norwegian-days.md`, which found the events call and changed the read (D89). T02 (#51; PR #51): the Norwegian adapter (D90), one live read of 27 requests. T03 (#52, #53; PRs #52 to #54): the checker checks one search an invocation, with a schedule a search 15 minutes apart (D91), Terry's Norwegian search configured, and the probe on the adapter, its one run recorded in `docs/runs/v0.5-norwegian.md`. T04 (#54; PR #57): the demo's runs and record, `docs/runs/v0.5-norwegian.md`. Every turn's dev lead is archived and its milestone removed |
| v0.6 Summaries | Epic card #28, [docs/epics/v0.6.md](epics/v0.6.md), its six questions settled with Terry (D96), proposed (D97) and approved (D98). **Done (D103)**: Terry accepted it on 2026-12-02 after T04's demo, and moved #28 and #56 to #62 to Completed himself. T01 (#56 to #59; PRs #59 to #62): the `summary`, `alert` and `watch` crates, the watch items, and Norwegian in the rehearsal (D99). T02 (#60; PR #63): the notifier, `notifier-lambda` (D100). T03 (#61; PRs #64, #65): the SES identity, the notifier on AWS at 10:30am UTC and `summary-run.yml` (D101). T04 (#62; PRs #66, #67): the demo, after the boundary's send lost its tag condition (D102), recorded in `docs/runs/v0.6-summaries.md`. Every turn's dev lead is archived and its milestone removed |
| v0.7 Accounts | [docs/epics/v0.7.md](epics/v0.7.md), approved (D105), cards #63 to #73. All eleven stories merged in five turns, PRs #68 to #80 (D108 to D119): the API at `https://api.itinerarywatch.com`, sign-in through Clerk, the checks from a queue, and Terry's watch moved to his user. The demo ran on 2026-12-05 ([docs/runs/v0.7-accounts.md](runs/v0.7-accounts.md)), and its step f on 2026-12-06. **Done (D130)**: Terry accepted v0.7 on 2026-12-06; the keeper moves #29 and #73 to Ready For Review, and completing them is Terry's. Every turn's dev lead is archived and its milestone removed |
| v0.8 Web app | [docs/epics/v0.8.md](epics/v0.8.md), approved (D122), epic card #76, cards #77 to #87. **T01 is done** (D123 to D129): PRs #81 to #86 merged by 2026-12-06 12:17am EST, cards #77 to #80 in Ready For Review, its dev lead archived at 11:49am EST and `v0.8-T01` removed. The web app is live at `https://itinerarywatch.com/` (a signed-out page only) from the Worker `itinerarywatch-web`, deployed by `deploy.yml`'s `web` job with Terry's token (D126); the API answers the CORS preflight with 204 (D127); API Gateway decodes paths before the function (D128); the sailing routes are deployed and unused until T03; the summaries' sailing links wait for T03-S02 to set the web origin (D124); and the cold start is measured, `docs/research/cold-start.md`, its fix chosen (D129). The `v0.7` milestone was stopped on Terry's word before v0.7's acceptance (D123). **T02 is done** (D131 to D136): PRs #87 to #90 merged by 2:38pm EST on 2026-12-06, so a person can sign in on the web (untested until T05's demo, D135), `/privacy` is live (D134), and the warming schedule keeps the API warm, re-measured in `docs/research/cold-start.md` (D133); cards #81 to #83 in Ready For Review, its dev lead archived and `v0.8-T02` removed. Email Routing for `privacy@` and Google's consent screen, In production, are live (D136). **T03 is done** (D137, D138): PRs #91 and #92 merged by 3:33pm EST on 2026-12-06, the watch pages and the sailing history page, with `ITINERARYWATCH_WEB_ORIGIN` set on the notifier so the summaries' sailing links are live; cards #84 and #85 in Ready For Review, its dev lead archived on Terry's word and `v0.8-T03` removed. **T04 is done** (D139): PR #93 merged at 5:30pm EST on 2026-12-06 after Terry saved Clerk's Account Portal fallbacks at `https://itinerarywatch.com/`, so the API serves no page, holds no publishable key, and `azp` allows the web origin alone; card #86 in Ready For Review, its dev lead archived on Terry's word and `v0.8-T04` removed |
| v0.9 Owner and self-hosting | [docs/epics/v0.9.md](epics/v0.9.md), approved (D149), epic card #31, cards #89 to #99. **T01 is done** (D150, D151): PRs #100, #98, #99 and #97 merged by 5:40am EST on 2026-12-07. The instance's values come from the one variable `ITINERARYWATCH_INSTANCE`, and `CLOUDFLARE_ZONE_ID` is removed; the probe and the sailing-id backfill are gone; `itinerarywatch-cfn-exec` is at v2, without `acm:RequestCertificate`; the admin claim and the `SETTINGS` item are in. **T02 is done** (D152 to D156): PRs #101, #102 and #103 merged by 10:55am EST on 2026-12-07; the admin API, alerts to every admin with the reminder setting, a paused line, and a check's time are deployed, and `OWNER`, `META` is no longer read. **T03 is done** (D157, D158): PRs #104 and #105 merged by 4:07pm EST; `/admin` is live and `docs/setup.md` is the guide. Cards #89 to #97 in Ready For Review. T04 waits on Terry's "Start T04" |
| AWS | The Sixbucks account (D46) bootstrapped by Terry (D48): the scoped policies (D47), `CDKToolkit-itinwatch`, the OIDC role `itinerarywatch-github-deploy`, and the repository variables `AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN`. The application stack holds the two tables, the checker and its two schedules (D91), the rehearsal and history functions, the notifier, invoked by the check that stores the day's last search, with a backstop schedule at 12:00pm UTC (D117; its first form was a 10:30am UTC schedule, D101), SES's identity for `itinerarywatch.com` with Easy DKIM, verified on 2026-12-02, and the GitHub roles `itinerarywatch-github-probe` and `itinerarywatch-github-history`. SES is in its sandbox until v1.0; Terry's own address is its one verified recipient, and Terry's watches are in `itinerarywatch-data`. The probe was removed by D150 and the owner item deleted by D156. Policy versions: `itinerarywatch-cfn-exec` v2 (2026-12-07, D150), `itinerarywatch-cfn-exec-2` v6 (2026-12-13, D162, v2 to v6 held) and `itinerarywatch-boundary` v3 (D117). The account's Lambda limit is 1,000 |
| The domain | `itinerarywatch.com` on Cloudflare Registrar and DNS, transfer-locked (D39) |
| The host | The architect's lease at `s` (D80), kept across turns and epics for a full day and released only on Terry's word (D63, D64), or after an hour with no proof of life (AGENTS.md); each turn's plan lease is sized from its plan and released once its work is merged. The disk is 50 GiB, at 23% on 2026-12-02, and survives a stop |
| Git identity | Settled in D54: commits on the host are authored and committed as Terry Ott, with his merges' address, from the checkout's `.git/config`. The three commits held for it were re-authored and pushed, with D54, as `a9d142d`; nothing is held unpushed. The 72 older pushed commits keep the host's hostname, and rewriting them is Terry's call |
| SSH aliases | agentspace's stable alias for this project's host (its D118, card #0284) is live as of 2026-11-30, and Terry's desktop preset "AgentSpace: ItineraryWatch" points at it, so a lease change no longer needs a new environment. Earlier, each architect lease had its own alias |

## Next

- **v0.10 Setup in one command is laid out and approved** (2026-12-13, about 4:05pm EST): its six
  questions settled with Terry (D165 to D171, Clerk researched in
  [docs/research/clerk-setup.md](research/clerk-setup.md)), [docs/epics/v0.10.md](epics/v0.10.md)
  proposed (D172) and approved (D173), twelve stories in four turns. **T01 starts at once, on
  Terry's word, before v0.9's acceptance**; its S04 (#103) waits on the 2026-12-14 alert. v0.9's
  step 6 is still due on 2026-12-14 ([docs/handoff-v0.9-to-v0.10.md](handoff-v0.9-to-v0.10.md)).
- **Read [docs/handoff-v0.9-to-v0.10.md](handoff-v0.9-to-v0.10.md) first when starting v0.10**:
  v0.9's end (demo step 6 on 2026-12-14, D164), the Backlog cards #100 to #103, and v0.10, setup in
  one command (D161): what Terry asked for, what the architect told him it could promise, what the
  walk says the command MUST do, and the questions to settle with Terry first, with its own "Start
  here".
- **v0.9's T01 is done** (2026-12-07, D150, D151). It started on Terry's word at about 9:30pm EST
  on 2026-12-06. Its four PRs were ready by about 1:00am EST and waited for Terry overnight; it
  resumed at about 4:55am. Terry set `ITINERARYWATCH_INSTANCE` (17 keys, checked from the host
  without printing the zone id), #100 merged at 5:03am with CloudFormation reporting no changes,
  and he removed `CLOUDFLARE_ZONE_ID`. He compared the three live policies with `main`'s files (all
  matched: `itinerarywatch-cfn-exec` v1, `-2` v5, the boundary v3) and applied
  `itinerarywatch-cfn-exec` v2, without `acm:RequestCertificate`; #98 then deleted the probe and
  the backfill, 8 resources, with nothing refused. #99 (admins from Clerk's claim,
  `{{user.public_metadata.admin}}`) and #97 (the settings item) are inert until T02. Terry raised
  `v0.9-T01`'s cap to 9 hours (D151). **Lessons**: a turn whose PRs wait on Terry overnight MUST
  have its cards moved to Needs Terry when he leaves (D107), not when the cap is passed; four
  stories' Rust builds took the host's disk to 84%, so a dev lead SHOULD run one build at a time
  and `cargo clean` each story's directory once its reviewer is done.
- **v0.9 Owner and self-hosting is laid out and approved** (2026-12-06, about 10:00pm EST): its ten
  questions settled with Terry (D147), [docs/epics/v0.9.md](epics/v0.9.md) proposed (D148) and
  approved (D149), eleven stories in five turns. Epic card #31 is In Progress and its stories,
  #89 to #99, in Ready For Work, and the `v0.9` milestone runs (cap 23 hours); **no turn starts
  until Terry says so.** Step g of v0.8 is still due after the
  notifier's 10:30am UTC run on 2026-12-07. **Terry's watch is the last January 2028 search**
  (D147, 10): remind him to move it on the web before its sailings sail.
- **Read [docs/handoff-v0.8-to-v0.9.md](handoff-v0.8-to-v0.9.md) first when starting v0.9**: it
  is v0.8's end, its step g, and v0.9's open questions in one place. **v0.8 is accepted** (D146):
  Terry completed epic #76 and cards #77 to #88 at 9:06pm EST on 2026-12-06.
- **Read [docs/handoff-v0.7-to-v0.8.md](handoff-v0.7-to-v0.8.md) first when starting v0.8**: it
  is v0.7's end, its step f, and v0.8's open questions in one place, with its own "Start here".
  [docs/handoff-v0.6-to-v0.7.md](handoff-v0.6-to-v0.7.md) is v0.6's, kept as history.
- **v0.8 Web app is laid out and approved** (2026-12-05, about 6:45pm EST): its twelve questions
  settled with Terry (D120), [docs/epics/v0.8.md](epics/v0.8.md) proposed (D121) and approved
  (D122), eleven stories in five turns. Its epic card goes to In Progress and its stories to Ready For
  Work; **no turn starts until Terry says so.** Step f of v0.7 is still due after 12:00pm UTC on
  2026-12-06.
- **v0.8's T01 is done** (2026-12-06): see "Where it stands". **Lessons from it**: a fix that rests
  on undocumented behaviour is proved by a request after its deploy, not by the documentation
  (D127's route did not work); and **every request an agent sends to the deployed API MUST be
  approved first** (D128).
- **v0.7 Accounts is laid out and approved** ([docs/epics/v0.7.md](epics/v0.7.md), D104, D105):
  eleven stories in five turns. Its epic card goes to In Progress and its stories to Ready For
  Work; no turn starts until Terry says so, and T01-S01's Clerk finding goes to Terry before T02.
- **v0.7's T01 is done** (D108): PRs #71, #68, #69 and #70 merged by 2026-12-02 about 9:00pm EST,
  cards #63 to #66 in Ready For Review, its dev lead archived and `v0.7-T01` removed from the
  milestone file. GitHub Actions' outage and agentspace's idle backstop stretched it to about 9
  hours of wall time, which led to D107's caps.
- **v0.7's T02 is done** (D110 to D112): it started on Terry's word at 4:42pm EST on 2026-12-03,
  and PRs #72 (`api-lambda`, the API's sign-in and the demo page) and #73 (`dispatcher-lambda`,
  the checker's queue path, the notifier and history function reading the watches) merged by
  5:32pm EST. Neither new function is deployed until T04 (D110).
- **v0.7's T03 is done** (D113): it started on Terry's word at 5:53pm EST on 2026-12-03, and PRs
  #74 (owner-only sends, deployed) and #75 (the API's five watch routes) merged by 6:30pm EST.
- **v0.7's T04 is done** (D115 to D117): it started on Terry's word at 8:52pm EST on 2026-12-04,
  and PRs #76 (the day's checks from the queue), #77 (the API on AWS) and the architect's #78 and
  #79 (two API Gateway tag permissions no schema test caught) merged by 1:35am EST on 2026-12-05.
  **The API is live at `https://api.itinerarywatch.com`**, on Terry's certificate (D115), its
  CNAME written by the deploy (D116). Policy versions: `itinerarywatch-boundary` v3 and
  `itinerarywatch-cfn-exec-2` v5, **at IAM's limit of five** (D117). Its dev lead is archived and
  `v0.7-T04` removed from the milestone file; cards #71 and #72 go to Ready For Review.
- **v0.7's T05 is done but for step f** (D118, D119): it started on Terry's word at 10:25am EST on
  2026-12-05, paused for lunch, and PR #80 (the demo's record, `docs/runs/v0.7-accounts.md`, and
  the READMEs) merged at about 6:05pm EST. **Terry's real watch is now owned by his user**, titled
  `2028-01 (Caribbean)` (his choice), id `3843e8bf...`, with both searches, and the v0.6 item
  `jan-2028-caribbean` is deleted (by 10:34pm UTC). Both users made, changed and removed a watch,
  and each read the other's as 404 (steps d and g); the second user has no watch. Its dev lead is
  archived and `v0.7-T05` removed from the milestone file. **Step f is the architect's, after
  12:00pm UTC on 2026-12-06**: one `history-show.yml` and one `summary-run.yml` `day` run, read in
  Terry's Chrome, written into the record's "Step f" section in a PR of the architect's own (a
  record, not code, D118); a Sent outcome asks Terry whether one email arrived. **Card #73 stays In
  Progress until then**, and then goes to Ready For Review; v0.7's acceptance is Terry's.
- **New cards in Ready For Work, outside v0.7** (2026-12-05): #74, keeping the API's Lambdas warm,
  measured first (Terry saw a slow first list); #75, `summary-run.yml`'s stale input description.
- **The first queued day, 2026-12-05, worked** (D117): `history-show.yml` run 47534755208 shows
  both searches read at 10:00am UTC from the queue, Celebrity's in 1 request with 6 sailings and
  Norwegian's in 27 with 13, both lines at once, and no changes. Each later day is checked the same
  way, after 12:00pm UTC; no agent can read the dead-letter queue (D43), so a missing check is
  asked of Terry. **A job summary is read in Terry's Chrome with the Claude in Chrome tools**: the
  API and an unsigned fetch of the page do not carry it.
- **v0.6 Summaries is done** (D103): the notifier emails a watch's daily summary and the owner's
  alert, on its own schedule at 10:30am UTC, and its first scheduled run on 2026-12-02 was quiet.
- **Each morning, the day's runs** (D117, replacing D91's schedules): the dispatcher queues the
  day's searches at 10:00am UTC, the checker takes them from the queue, the day's last check
  invokes the notifier, and its backstop runs at 12:00pm UTC. A change emails Terry by itself.
  To read them: one `history-show.yml`, and, only after 12:00pm UTC, one `summary-run.yml` with
  `day`, which then sends nothing and shows the decision; **never a day run between 12:00am UTC
  and the day's last check** ([infra/README.md](../infra/README.md)). Both answers are only in
  their job summaries, read in Terry's Chrome or pasted by him.
- **How leases work now is AGENTS.md's "Starting and ending work on agentspace"** (PR #106,
  agentspace v1.05), which wins over this file. A turn's lease is a plan lease; **a host is
  resized only when a turn needs more than the architect's lease holds**, and then the architect's
  lease is released first, which ends this session, so bring this file up to date and push it
  before each turn's close. On 2026-12-12 T04's lease (size `s`) was made beside the architect's
  with no restart. **A host with no proof of life for an hour loses every lease and stops**, even
  while the architect waits on Terry; a long quiet job runs under `agentspace-touch --`.
- **agentspace's idle backstop** (D70) is now the one-hour proof of life above; its earlier 2- and
  5-hour forms are history.
- **The host's disk was grown to 34 GiB on 2026-11-30** after T03's two build directories took it
  to 87%; each story's target directory is about 5 GiB, so a dev lead MUST delete it as soon as its
  PR merges (D73), not at the turn's end.
- **v0.2 to v0.6 are done** (D55, D62, D85, D95, D103).
- **Norwegian's cache:** no request gets a fresh copy past Akamai's, and none MAY try (D89); each
  read reports every response's `cdn-cache`, so a stale copy can be spotted. The two live reads on
  2026-12-01 saw 4 and 10 `HIT` of 27. D61's two missing Celebrity checks are made (D88, PR #48).
- **How a turn runs, as settled today:** a turn's milestone starts once its dev lead is running
  (D82); the architect edits `scripts/milestones.json` and tells the keeper (D84); the architect
  archives each dev lead itself, retrying once if refused (D79), and then removes its leftover
  worktree, since the app's archive does not; stories are brought up to date by merging main in,
  never by a force-push, which auto mode refuses; each worktree builds into its own target
  directory (D73); every Markdown file passes `npm run lint:md` (D69), so run it before every push
  of `docs/`, and push only if it passes.
- **Dev leads are named `ItineraryWatch v<epic> T<nn> dev lead (EC2)`** (D78).
- **Dates and times in the web UI follow D67**: `YYYY-MM-DD`, `h:mmam`, and never a `T` separator.

## Open questions

- **D11:** whether the backend's parts ship as one program or several, now on Lambda.
- **D47:** three accepted gaps in the scoped policy, which a later epic MAY close if AWS adds
  conditions for them.
- **v0.5 (Norwegian):** card #14's relay is overtaken by the move to AWS (D34); Norwegian's market
  MUST still be checked on every read (D33).
- **D92:** the repository is public since 2026-12-01, and the account id is a secret. Whether to
  protect `main` now that the plan allows it (D50) is Terry's call.
- **A watch whose only send failed reads `sent`** (D103): for the architect to decide in v0.7.
- **D83:** for v0.7, Terry's call on caching the API's per-user responses in the browser only, and
  whether a CDN is worth it for anything not per user.
- **The probe's and the checker's searches are for January 2028** (`crates/README.md`): they MUST
  move to a later month before their sailings have sailed.

## Terry

- **His global instructions apply**: RFC 2119 wording in documents, a capital at the start of every
  line, times as `h:mmam` in the laptop's zone, humor in conversation only, and "git is a superset of
  memory".
- **He prefers Rust, then Go, then Python, then TypeScript** (D38), us-east-2 never us-east-1 (D39),
  and plain requests over a browser (D32).
- **He is direct and quick**: short answers such as "Start T03" or "Scope it first" are decisions.
  Confirm an ambiguous one rather than guess, as with "Scale" on 2026-11-29.
