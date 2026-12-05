# Handoff: from v0.7 Accounts to v0.8 Web app

RFC 2119 keywords; the capitals are load-bearing.

> **Written 2026-12-05, about 6:30pm EST, by the architect that ran v0.7**, for the architect that
> starts v0.8 after Terry's `/clear` (D65), in this session or a new one. It assumes you have read
> [AGENTS.md](../AGENTS.md). It is a snapshot of one epic's end; the standing handoff is
> [docs/handoff-architect.md](handoff-architect.md), and where they disagree, that file,
> AGENTS.md and `docs/decisions.md` win, and the disagreement is a bug to fix here.

## The short version

- **v0.7 Accounts has all eleven stories merged** (T01 to T05, PRs #68 to #80), and its demo ran on
  2026-12-05 ([docs/runs/v0.7-accounts.md](runs/v0.7-accounts.md)). **One step is left, step f**:
  the next day's check, due after 12:00pm UTC on 2026-12-06, which the architect runs, reads and
  writes into the record. **Accepting v0.7 is Terry's**, after step f. Until he does, v0.7's epic card
  stays In Progress and the `v0.7` milestone keeps running; story card #73 stays In Progress until
  step f is written.
- **ItineraryWatch now has accounts**: the API is live at `https://api.itinerarywatch.com`, sign-in
  goes through Clerk's production instance, and each user's watches are their own. Two users exist:
  Terry's, signed in with Google, and a second user at another address of Terry's, signed in with
  a password. **Terry's real watch is owned by his user**, titled `2028-01 (Caribbean)` (his choice),
  id `3843e8bf...`, with both of his searches; the v0.6 item `jan-2028-caribbean` is deleted. The
  second user has no watch.
- **Each UTC day's checks run from the queue** (D117): the dispatcher at 10:00am UTC, the day's last
  check invokes the notifier, and its backstop runs at 12:00pm UTC. The notifier emails an owned
  watch's owner only.
- **v0.8 Web app is next and not laid out.** Terry asked on 2026-12-05 to move on to it; **its
  stories MUST be laid out and approved by Terry before any turn starts** (D18, D42), and the
  `v0.8` milestone starts only on his approval.
- **The architect MUST NOT write code** (D118, Terry's standing order of 2026-12-05): every change
  to code, tests, infrastructure or workflows is a dev lead's, on the host. The architect writes
  decisions, handoffs, briefs, run records and the milestone file.
- **No dev lead and no turn milestone is open**: T05's dev lead is archived and `v0.7-T05` is
  stopped. `scripts/milestones.json` holds `v0.7` only.

## Start here

**Do these in order.**

1. **Read [AGENTS.md](../AGENTS.md), then this file, then
   [docs/handoff-architect.md](handoff-architect.md), then [docs/decisions.md](decisions.md) from D1
   to the end, then [docs/roadmap.md](roadmap.md) and [docs/epics/v0.7.md](epics/v0.7.md).** D104
   to D119 were made during v0.7, from 2026-12-02 to 2026-12-05.
2. **Pull `main`**: it is at the commit that added this file, or later. Arm no mailbox watcher
   (D56).
3. **Send the keeper one line with `SendMessage`** saying you are back with fresh context. The
   keeper is the laptop session "ItineraryWatch Agentspace keeper (laptop)" (D78), session id
   `local_8e090051-42dd-4388-a7c6-07d5e1447fb2`; reply to the `from` on its messages.
4. **If it is after 12:00pm UTC on 2026-12-06 and the record's "Step f" still says "To be filled in
   by the architect", do step f first**:
   - Dispatch `gh workflow run history-show.yml --ref main` and
     `gh workflow run summary-run.yml --ref main -f run=day`, and wait for each with
     `gh run watch`.
   - **Read each job summary in Terry's Chrome with the Claude in Chrome tools** (load the
     `chrome-browser` skill first): the API and an unsigned fetch do not carry it.
   - **`history-show.yml` SHOULD show** both searches, `2ff0fe2a...b2dfe` (Norwegian) and
     `3068bd77...defd4` (Celebrity), read on 2026-12-06 from about 10:00am UTC.
   - **`summary-run.yml` `day` SHOULD show** 2026-12-06, one watch whose id starts `3843e8bf`,
     claimed before, both searches decided, and "Result: nothing failed." **If its outcome is Sent,
     ask Terry whether one email arrived.**
   - **Never make a `day` run between 12:00am UTC and that day's last check**: it would decide the
     day before its checks and claim it.
   - **Write the results into the record's "Step f" section**, with no address, token, Clerk id or
     account id (D92), run `npm run lint:md`, and push to `main`. Then ask the keeper to move card
     #73 to Ready For Review, and **ask Terry whether he accepts v0.7**. His acceptance is the next
     D-number; then the `v0.7` entry leaves `scripts/milestones.json`, the keeper sends `stop`, and
     the epic card leaves In Progress (AGENTS.md, "Releases and turns").
5. **Then lay out v0.8 with Terry**: put [the questions below](#v08-the-questions-to-settle-first)
   to him one at a time, each with a recommendation, record each answer as a decision, then write
   `docs/epics/v0.8.md` in v0.7's shape (its rules, design calls, "What Terry provides", stories
   and plan block) and ask him to approve it. **No turn starts before he does.**

## Where v0.7 ended

| What | State |
| --- | --- |
| The epic | [docs/epics/v0.7.md](epics/v0.7.md), eleven stories in five turns, cards #63 to #73, PRs #68 to #80 (D104 to D119). Every turn's dev lead is archived and its milestone stopped |
| The code | `api-lambda`: the REST API's routes for a user and their watches, and the demo page at `/` (D106, D113). `dispatcher-lambda` and the checker's queue path (D117). The notifier emails an owned watch's owner, and still reads a v0.6 watch, though none is left (D110) |
| The API | An HTTP API at `https://api.itinerarywatch.com`, throttled at 10 a second with bursts of 20, on Terry's ACM certificate in `us-east-2` (D115), its `api` CNAME written by `deploy.yml` with a Cloudflare token only the deploy holds (D116) |
| The queue | `itinerarywatch-checks.fifo`: the dispatcher at 10:00am UTC, the checker at reserved concurrency 5, each message received once, and the backstop at 12:00pm UTC (D117) |
| Clerk | The production instance, issuer `https://clerk.itinerarywatch.com`; password and Google sign-in, by invitation only (D114). Its keys are in Clerk and the stack's configuration, never in the repository |
| Google | Terry's OAuth client stays in Testing: only a Google account on its test-user list can sign in with Google (D114). Publishing it needs a home page and a privacy policy, and v0.8 MAY do it |
| SES | Still in its sandbox (D104, D119). Two verified addresses: Terry's and the second user's |
| The table | Terry's and the second user's user items and identities; the owner item with Terry's `userId`; Terry's owned watch `3843e8bf...`; the searches' history under their unchanged ids |
| AWS policies | `itinerarywatch-boundary` v3 and `itinerarywatch-cfn-exec-2` v5, **at IAM's limit of five versions**: the next change to cfn-exec-2 MUST first have Terry delete an old version (D117). `acm:RequestCertificate` is still in it and SHOULD be dropped then (D115) |
| GitHub | `history-show.yml`, `summary-run.yml` and `check-run.yml` by hand; a hand run of the checker is `{"list":"searches"}` then `{"searchId": ...}` (D117) |
| The record | [docs/runs/v0.7-accounts.md](runs/v0.7-accounts.md): steps a, c, d, e and g, with step f to come |
| The board | Cards #74 (keeping the API's Lambdas warm, measured first) and #75 (`summary-run.yml`'s stale input description) in Ready For Work, outside any epic |
| The host | The architect's lease (D80), kept on Terry's word on 2026-12-05 evening. T05's lease lapses at 12:53am EST on 2026-12-06 and has no work on it |

## What v0.7 taught about running the work

- **The architect wrote two PRs itself (#78, #79) and Terry stopped it**: D118. A fix the architect
  finds goes to a dev lead, even a one-line one.
- **Deploy permissions are found missing only at deploy**: #77's deploy needed `apigateway:POST` on
  tags, and #78's `apigateway:TagResource`, each a new policy version Terry applied. A story that
  adds a new kind of AWS resource SHOULD have its dev lead list the CloudFormation calls it makes,
  and have the simulator check them before the PR merges.
- **A demo script MUST cover the epic's demo sentence word for word.** T05's script had one user do
  the whole make, change and remove cycle and the other read the 404; the reviewer caught that the
  epic said "each", and Terry ran the other half (step g) the same evening.
- **Ask Terry only for what an agent may hold**: yes or no, a status code, and an id's first 8
  hexadecimal characters; never a full id, an address or a token. He sometimes gives fewer
  characters; ask again rather than guess.
- **Check a time against the clock before relaying it**: the architect relayed "about 5:40pm" for a
  step done by 5:34pm, and the record had to be corrected.
- **Chrome's Incognito windows share one session**: a second user needs a normal window and an
  Incognito one, or a second profile.
- **A squash-merged PR conflicts with the next one built on it**: merge with
  `git merge-tree --write-tree --merge-base <first PR's head> origin/main <second's head>`, and, when
  it is clean and its tree equals the second's, commit that tree with both parents, push, and merge.
- **Terry chooses his own titles and names**: the script said `Jan 2028 Caribbean` and he typed
  `2028-01 (Caribbean)`. Record what he chose; it is not a fault.

## v0.8: the questions to settle first

**[docs/roadmap.md](roadmap.md)'s v0.8, Web app: the Svelte frontend on Cloudflare at
`itinerarywatch.com` (D40): sign-in, watches, and each sailing's history page, linked from the
summaries.** Its demo: Terry signs in on the web, makes "Jan 2028 (Caribbean)" with both lines'
searches, and opens a sailing's history from a link in his summary. **These are the calls to put
to Terry**, each with a recommendation:

- **The demo's watch already exists**: Terry's `2028-01 (Caribbean)` was made through the demo
  page in v0.7. Whether v0.8's demo makes a new watch on the web, or shows, changes and removes a
  throwaway beside his real one.
- **How Cloudflare builds and serves the frontend** (D13, D40): Workers' static assets or Pages,
  built in GitHub Actions or by Cloudflare from the repository. **It needs a Cloudflare token with
  more than DNS**, and D116's token is scoped to DNS only: Terry makes a second one, held only by
  the deploy, as D116's is.
- **Sign-in on the web through Clerk** (D106): `https://itinerarywatch.com` is added to the API's
  allowed `azp` origins and to Clerk's allowed origins, and the API answers CORS for it.
- **The sailing's history page**: which API routes it needs (a sailing's versions, its changes and
  its checks), who may read a sailing (any signed-in user whose watch holds its search, or only the
  owner's), and the time zone a time with one is shown in (D67's open point: the user's
  `timeZone`, or the browser's).
- **Summary links** (D96, item 6; D11): each sailing in a summary links to its history page on
  `itinerarywatch.com`, which changes the notifier and the email's text.
- **Caching** (D83, D104): per-user responses stay `private`; whether the frontend's static files
  get a long cache with hashed names.
- **The demo page at `/` MUST be removed when v0.8's web app ships** (D106): which story removes it,
  and when the API's `/` answers 404 instead.
- **Google's OAuth app** MAY be published in v0.8 (D114): it needs a home page and a privacy policy.
  Whether v0.8 writes them, or the app stays in Testing until v1.0.
- **The frontend's toolchain**: its own `package.json`, not the root one (D77), TypeScript under D28
  to D30, and how CI checks it.
- **Cards #74 and #75**: the architect proposed folding them into v0.8 as early, small stories. #74
  MUST measure the cold start before choosing a fix; #75 is a workflow's description only.
- **What Terry provides first**: the roadmap's row ("`itinerarywatch.com` moved to Cloudflare") is
  done (D39); the new Cloudflare token above is the likely one.

## Waiting on Terry

- **Accepting v0.7**, after step f.
- **Deleting an old version of `itinerarywatch-cfn-exec-2`** before its next change (D117).
- **Protecting `main`** (D50, D92), and **the stale branch `claude/e0.4-t01-s02-cleanups-wip`** on
  GitHub, superseded by PR #38.

## Open points carried forward

- **Terry's dad joins after v1.0** (D119): his Google test-user entry, his invitation and his SES
  verification all wait.
- **The searches are for January 2028**: the probe's, the checker's and Terry's watch's MUST move to
  a later month before their sailings have sailed.
- **A `SCENIC` Norwegian event has not been seen** (D90): the first one SHOULD be checked against
  Norwegian's page.
- **Norwegian's cache**: no request gets a fresh copy past Akamai's, and none MAY try (D89).
- **For v1.0:** SES's production access, a custom MAIL FROM domain with its SPF record, and the
  family's addresses verified.
