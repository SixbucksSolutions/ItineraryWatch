# Handoff: v0.9's end, and v0.10, setup in one command

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-13 at about 3:20pm EST by the architect, before Terry's `/clear`**, so that a
> fresh context can lay out epic v0.10 from D161. It assumes you have read
> [AGENTS.md](../AGENTS.md) and [handoff-architect.md](handoff-architect.md). Where this file and
> those or [decisions.md](decisions.md) disagree, they win, and the disagreement is a bug to fix
> here.

## Start here

1. **Pull `main`.** It is at the commit that added this file, or later.
2. **Send the keeper one line with `SendMessage`** (the laptop session "ItineraryWatch Agentspace
   keeper (laptop)", D78) saying the architect is back with fresh context.
3. **Read D147 to D164 in [decisions.md](decisions.md)**, at least: v0.9's design, then T04's and
   T05's calls. **D161 is this epic's charter**, and D160, D162 and D164 are the failures it MUST
   design out.
4. **Read part 2 of [runs/v0.9-owner-and-self-hosting.md](runs/v0.9-owner-and-self-hosting.md)**:
   "What failed", "The inventory of hand steps" (every step Terry did by hand, by guide section,
   with each gap's cause) and "Part 2 raised". **The inventory is the epic's input** (D161).
5. **Read [setup.md](setup.md) whole**: it is what the automation replaces, step by step, and
   holds every fix the walk found.
6. **Then do "What to do first", below**, one question to Terry at a time.

## Where v0.9 stands

- **T01 to T05 are done**; their cards, #89 to #99, are in Ready For Review. The `v0.9` milestone
  runs (cap 28.25 hours); no turn milestone runs, and no dev lead is live.
- **Demo part 1's step 6 is the one thing left**, and it is tomorrow's, 2026-12-14 (D164). The
  2026-12-13 admins' alert was decided and claimed, and SES refused the send: Terry's sign-in
  address is lower-case, and his verified address has capitals. He verified the lower-case form at
  about 3:00pm EST on 2026-12-13 (`true`). **Expect the alert about 5:00 to 5:15am EST, no later
  than 7:00am, subject `ItineraryWatch: 1 search alert on 2026-12-14`**, "Celebrity: started
  failing.", reason `empty_unconfirmed`. Then Terry removes the throwaway watch `5f96c854`,
  `/admin` lists only his two real searches, and the outcome, with D164's cause proved, is added
  to step 6 of the run record. **Card #98 stays in Ready For Review until then.** If the alert
  fails again, the notifier's log (`/aws/lambda/itinerarywatch-notifier`, lines with `admins:`)
  and the admins' day item (`OWNER`, `DAY#2026-12-14`, `result.sends[].error`) say why; Terry
  reads both with his own credentials, as he did on 2026-12-13.
- **v0.9 is accepted only on Terry's word** (D84's rule 1), after step 6. Its epic card #31 stays In
  Progress until then. **v0.10 MAY be laid out and approved before that**, since laying it out
  starts no milestone; its turns SHOULD wait for v0.9's acceptance unless Terry says otherwise.
- **The host**: the architect's lease runs to 2026-12-14 2:49pm EST. The keeper renews or remakes
  it; tell the keeper when Terry stops for the night and when he resumes.

## Cards in Backlog, from v0.9

| Card | What | Decision |
| --- | --- | --- |
| #100 | The Cloudflare Workers token's Legacy "Workers Scripts" permission, until the newer one is proved | T05, Terry's ask |
| #101 | `itinerarywatch-cfn-exec-2` allows `lambda:GetEventSourceMapping` on `*` in `us-east-2`, so a stack delete works | D162 |
| #102 | Six workflow messages point at `infra/README.md`'s bootstrap step, not `docs/setup.md` | D158 (b), D163 |
| #103 | Lower-case every address ItineraryWatch stores or sends to; verify the lower-case form in SES. **Build only after the 2026-12-14 alert proves the cause** | D164 |

**Still to put to Terry**: a card for a configurable Worker name. `itinerarywatch-web` is fixed in
`web/wrangler.jsonc`, so one Cloudflare account holds one instance; that is why the walk needed a
new Cloudflare account. **#101 and #103 belong in v0.10** if Terry agrees: the one command's
teardown needs #101, and its SES step needs #103's rule.

## v0.10: what Terry asked for

**Terry, 2026-12-12, verbatim (D161)**: "this deployment process is awful/unacceptable. We have CDK
and Clerk has MCP and we need to make this as close to a 'fill out one JSON file with domain name
and click go' as possible. This like 90 minutes of my time is not okay. automation needs to do
99.9% of this".

**Terry, 2026-12-13, asking for fresh context**: "Let's attack this with fresh context", after
asking how confident the architect was of "a very pleasant CX by the end of today".

**What the architect told him, at 3:13pm EST on 2026-12-13**, so the next context does not promise
more:

- **A very pleasant setup, proved on a fresh account, by that night: about 10 to 15%.** It is
  proved only by another throwaway walk (new AWS member account, Cloudflare account and Clerk
  application, then a teardown); DNS, certificates and Clerk's domain checks wait on the outside
  world for about an hour even when automated; **no agent can test against the real accounts**
  (D43, D45, D116), so every bug in a real call costs Terry a round trip; and **whether Clerk's API
  can do the production instance's work is unknown.**
- **About 70% that day: one values file and one command for the AWS and GitHub half, plus the
  Cloudflare DNS records from the same file**, built and tested but walked only at the next sitting.
- **The whole thing: two or three sittings**, ending in a throwaway walk of well under an hour of
  Terry's time, with a one-command teardown.
- **The architect offered to lay out v0.10 with the Clerk question first.** Terry has not answered
  that offer; he asked for this handoff instead.

## What the walk says the command MUST do

**From the run record's inventory**, grouped; each is a hand step today. The numbers are the
record's "What failed".

- **Values typed or copied by hand caused failures 2, 4 and 7**: `githubRepository`'s case,
  `cloudflareZoneId` from the wrong account, and the PEM key's extra newline. **The command MUST
  read each such value from its source** (GitHub's API, Cloudflare's API by the zone's name and the
  token's account, Clerk's), not ask for it, where a credential the owner already holds allows.
- **The GitHub variable was set seven times**, since it holds a copy of the values file. **The
  command MUST set it once, from the file, after everything it derives is in the file.**
- **Ten DNS records were added by hand** (Clerk's six, the certificate's validation record, SES's
  three DKIM records), and one batch went into the wrong account (failure 6). **The command MUST
  write them through Cloudflare's API, into the zone it has checked belongs to the token's
  account.**
- **AWS, in order**: the identity check, the three policies (D47), the bootstrap with them, the
  deploy role's stack (`--exclusively`, D158 (d)), API Gateway's service-linked role (D160), the
  SES domain identity and each address in lower-case (D164), and the API's certificate. **Each
  step MUST be idempotent**, so that a run stopped half-way is simply run again.
- **Checks before anything is made**: the account is the one the values name; Lambda's
  concurrency limit is at least 108 (record, section 1); the zone is in the token's account and
  nowhere else it can see; the values pass `instance_from_environment`.
- **The teardown, as one command too**, with the same identity check before each delete, and the
  guide's section 9 fixes (D162's fallback until #101, the bucket emptied by the CLI, both
  copies of a zone, the User API tokens).

## What stays by hand (D161)

Making the AWS member account, the Cloudflare account and the Clerk application; buying or
choosing the domain; paying; Cloudflare's first API token (the command cannot make a token without
one); clicking SES's verification link; and whatever of Clerk's production instance its API cannot
do. **Each MUST be a short, checked step in the guide**, and the command MUST say which one it is
waiting on.

## What to do first

**Lay the epic out as v0.9 was** (D147 to D149): settle its questions with Terry one at a time,
each with a recommendation, then propose `docs/epics/v0.10.md`, then ask for approval. The
questions the architect sees, in the order to ask them:

1. **How much of Clerk's production instance can an owner's own Clerk credential set up?** This is
   **a research story, first**, written from Clerk's public documentation only: its Backend API,
   its Platform API if it has one, and what its MCP server offers. Making the production instance,
   connecting the domain and reading its DNS records, the session token's claims (`email`,
   `admin`), the Account Portal's redirects, invite-only, the JWT public key and the publishable
   key. **No agent MAY sign in to Clerk or call its API** (v0.9's brief, D116's spirit): the story
   reads documentation and reports; Terry proves any call.
2. **Where the command runs, and in what.** The owner's computer (Terry's is Windows, PowerShell
   7) or the fork's GitHub Actions (which already holds OIDC to AWS once the deploy role exists).
   The architect's leaning: **a Python command under `infra/`, run with `uv`**, since the CDK app
   and its checks are Python already and it runs the same in PowerShell and bash; but ask.
3. **The values file's shape**: today's `instance.example.json` (17 keys) or a shorter one from
   which the command derives the rest (the domain alone gives `apiDomainName`, `webOrigin`,
   `emailDomain`, `clerkIssuer`, `clerkFrontendApiOrigin`).
4. **Where the owner's credentials come from**: the AWS profile, a `gh` login, the Cloudflare
   token, a Clerk key. **None MAY be written into the values file or committed**, and none MAY
   reach an agent (D43, D45, D116, D92).
5. **Whether #101, #103 and the Worker name join the epic.**
6. **The proof**: a throwaway walk with the command, as v0.9's part 2 was, with its record and a
   target for Terry's time.

**The architect MUST NOT write code** (D118): every story is a dev lead's, in a PR the architect
reviews. **No session MAY hold a credential of an instance** (D116).

## Terry, these two days

- **He finished the walk on 2026-12-12** after calling it unacceptable, and was away for an hour at
  step 61 without notice; a step that waits on him SHOULD say so plainly, and the keeper keeps the
  leases alive.
- **He closes the desktop app by accident at times**; the sessions survive it.
- **He diagnosed two failures himself**: the Clerk records in the wrong Cloudflare account, and the
  address's case. **Ask him what he suspects** before a long diagnosis.
