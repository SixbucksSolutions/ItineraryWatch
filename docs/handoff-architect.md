# Handoff: to the next architect, after v0.2

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-11-29 by ItineraryWatch's first architect on the host**, before its session ended
> for the host's resize to `l` (D49), and **updated 2026-11-30 by the next one** once v0.2's demo
> was done (D55). It assumes you have read [AGENTS.md](../AGENTS.md). Where this
> file and AGENTS.md or `docs/decisions.md` disagree, those win, and the disagreement is a bug to
> fix here.

## Start here

1. **Read [AGENTS.md](../AGENTS.md), then this file, then [docs/decisions.md](decisions.md) from D1
   to the end.** The decisions are the design; this file is how the work is run, and where it
   stands.
2. **Arm the inbox watcher** on `keeper_to_arch` under the Monitor tool, and re-arm it each time it
   expires: `/home/ubuntu/ItineraryWatch/scripts/mailbox.sh watch keeper_to_arch 2>&1`, with a 30
   minute timeout (D22). Its ids file, `~/.config/agent-mailbox/itinerarywatch-keeper.json`, and its
   cursor stay on the host between leases. A `read failed` line followed by `reads again` is a
   queue blip; a `read failed` that stays means the lease's port forward is down.
3. **Send the keeper one line on `arch_to_keeper`** saying the new architect has started
   (`scripts/mailbox.sh send arch_to_keeper "<text>"`).
4. **Then ask Terry whether to lay out v0.3's stories**: see [Next: v0.3](#next-v03).

## How the work is run

**These are practices this project settled into on 2026-11-29. Each one that is a rule is also a
decision or in AGENTS.md; this list says where.**

- **Terry decides, one question at a time.** Ask one question, with a recommendation and the
  choices. Record each of his calls as the next D-number, quoting him, in the same push as the
  change it makes. A changed decision is marked "(replaced by Dn)" and kept, never deleted.
- **Walking Terry through anything on his machine: one step per turn**, each with the exact
  command, what to expect, and one question about what it printed. He asked for "baby steps".
- **Turns.** For each turn: ask the keeper for its lease, milestone and card moves, wait for its
  "GO-AHEAD", then start the dev lead with `start_session` (`fresh`, its own worktree) and a full
  brief. The app refuses to start a session while Terry is on Remote Control; ask him to say
  "start" from the desktop app.
- **A dev lead's brief MUST say**: read AGENTS.md, the decisions and the epic first; the stories and
  their cards; **run each story's subagents exactly as the plan block names them, strictly in its
  `after` order** (v0.1's T03 ran 7 agents against a plan of 4); under 3 hours a story; one branch
  and one PR per story; no credential on the host (D43, D45); the shared Cargo target dir; no secret,
  account id or host address in anything; it cannot write the board; times as `h:mmam`.
- **Merging.** Review each PR's diff yourself, wait for CI with `gh pr checks <n> --watch`, then
  `gh pr merge <n> --squash --subject "<story> <title> (#n)"` **without `--delete-branch`**, which
  deletes the local branch and has removed a live dev lead's worktree; delete only the remote branch
  with `gh api -X DELETE repos/SixbucksSolutions/ItineraryWatch/git/refs/heads/<branch>`. After each
  merge, ask the keeper to move the story's card to Ready For Review with a comment (Bot cannot go
  straight from Ready For Work to Ready For Review, nor into Completed: Terry completes cards).
- **A turn ends** when all its PRs are merged: tell the keeper, which tells agentspace, waits for its
  record and releases the turn's lease; then archive the dev lead (D27), tell the keeper so it
  stops the turn's milestone (D31), and remove the turn's worktrees and scratch once
  `git status` shows nothing uncommitted.
- **Review checks that have mattered:** a PR's branch is behind `main` (a rebase can silently drop
  decisions; check `git diff --stat main FETCH_HEAD -- docs`); IAM statements reaching resources
  outside ItineraryWatch in the shared account (D46, D47); a reader that counts a 200 as a read
  (D9); a market not checked (D33); a request that could loop or retry against a cruise line.
- **Keeper messages arrive truncated** in the Monitor notification; read the whole one with a
  temporary state dir: `d=$(mktemp -d); printf '%s' <previous id> > $d/keeper_to_arch.cursor;
  MAILBOX_STATE_DIR=$d scripts/mailbox.sh watch keeper_to_arch --once`.
- **Disk:** agentspace grows the root past 80%. Rust `target/` dirs grew fastest; AGENTS.md's
  "Building on the host" keeps one shared target dir.

## Where it stands

**As of 2026-11-30, about 3:00am EST, with v0.2's demo done (D55) and the architect's lease about
to be released.** If a line here is
stale, `docs/decisions.md` and `git log` are right.

| What | State |
|---|---|
| The design | D1 to D54. On AWS in `us-east-2`, Rust on Lambda, DynamoDB, CDK in Python, Cloudflare for DNS and the frontend, Clerk, SES |
| v0.1 | Aborted in T04 (D36). Its research and runs are in `docs/research/` and `docs/runs/`, and its Worker and secrets are gone |
| The roadmap | v0.2 to v1.0, approved (D42), in [docs/roadmap.md](roadmap.md) |
| v0.2 Reach on AWS | Epic card #15, [docs/epics/v0.2.md](epics/v0.2.md). T01 (#16, #17), T02 (#19, #20, #24) and T03 (#21, #22, #18) merged: the Rust workspace and CDK app, the client check, v0.1's teardown, the scoped policies, both readers (D50) and the deploy workflow. The first deploy through OIDC is green (run 46319824367, 2026-11-29), with an empty application stack. T04 (#23) merged on 2026-11-30 (PRs #28 to #30): the probe, its role (D51) and the AWS verdict, `docs/reach.md`. **Done (D55)**: Terry ran the probe himself on 2026-11-30 (run 5) and accepted the verdict; the keeper moves #15 to Ready For Review and stops the `v0.2` milestone, and completing #15 is Terry's |
| AWS | The Sixbucks account (D46) bootstrapped by Terry (D48): the scoped policies (D47), `CDKToolkit-itinwatch`, the OIDC role `itinerarywatch-github-deploy`, and the repository variables `AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN` |
| The domain | `itinerarywatch.com` on Cloudflare Registrar and DNS, transfer-locked (D39) |
| The host | `l` (D49). After v0.2's demo on 2026-11-30, the keeper releases the architect's lease last (D25), so that agentspace can watch its guard stop the host (agentspace's v1.0 check). The host's disk survives the stop. The next architect starts once the keeper has a new lease |
| Git identity | Settled in D54: commits on the host are authored and committed as Terry Ott, with his merges' address, from the checkout's `.git/config`. The three commits held for it were re-authored and pushed, with D54, as `a9d142d`; nothing is held unpushed. The 72 older pushed commits keep the host's hostname, and rewriting them is Terry's call |
| SSH aliases | agentspace's stable alias for this project's host (its D118, card #0284) is live as of 2026-11-30, and Terry's desktop preset "AgentSpace: ItineraryWatch" points at it, so a lease change no longer needs a new environment. Earlier, each architect lease had its own alias |

## Next: v0.3

- **v0.2 is done** (D55). Its demo was Terry running `probe-run.yml` and reading
  [docs/reach.md](reach.md); his run is run 5 in [docs/runs/v0.2-probe.md](runs/v0.2-probe.md).
- **v0.3 Celebrity is next** in [docs/roadmap.md](roadmap.md): the Celebrity adapter in Rust. **Its
  stories MUST NOT be laid out until Terry says so** (D18, D42). Ask him, with a recommendation.
- **Carry in from v0.2:** Celebrity's market headers are still unknown and a later epic SHOULD find
  them (D50); and Norwegian's sailings calls came back `REVALIDATE` in run 5, where they were `HIT`
  in runs 2 to 4, so Akamai's cache on Norwegian MAY lag live changes, which matters for v0.4's
  history and v0.5's adapter.

## Open questions

- **D9:** how often the owner is emailed while a search keeps failing.
- **D11:** whether the backend's parts ship as one program or several, now on Lambda.
- **D45:** agentspace narrows the host's instance role under its card #0283.
- **D47:** three accepted gaps in the scoped policy, which a later epic MAY close if AWS adds
  conditions for them.
- **v0.4 (Norwegian):** card #14's relay is overtaken by the move to AWS (D34); Norwegian's market
  MUST still be checked on every read (D33).

## Terry

- **His global instructions apply**: RFC 2119 wording in documents, a capital at the start of every
  line, times as `h:mmam` in the laptop's zone, humor in conversation only, and "git is a superset of
  memory".
- **He prefers Rust, then Go, then Python, then TypeScript** (D38), us-east-2 never us-east-1 (D39),
  and plain requests over a browser (D32).
- **He is direct and quick**: short answers such as "Start T03" or "Scope it first" are decisions.
  Confirm an ambiguous one rather than guess, as with "Scale" on 2026-11-29.
