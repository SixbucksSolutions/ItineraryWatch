# Decisions

RFC 2119 keywords; the capitals are load-bearing.

ItineraryWatch's design calls, numbered from D1. **Each decision MUST be recorded before or with the
change that makes it.** A changed decision MUST NOT be deleted: it says what replaced it, and the
replacement says what it replaces.

## D1: Agents run on an agentspace lease; only the architect stays on the laptop (changed by D8 and D56)

**Terry, 2026-11-29.**

- **Every dev lead and subagent MUST run on ItineraryWatch's agentspace host**, a `linux/arm64`
  lease for the project `itinerarywatch`, in `/home/ubuntu/ItineraryWatch`, started in the Claude
  desktop app's SSH environment for that host. **None MAY run on the laptop.** Only the architect
  runs on the laptop.
- **The architect creates, renews and releases the lease** with the installed CLI,
  `%USERPROFILE%\.agentspace\bin\agentspace.exe`, by its full path.
  - Before the first epic carries its `agentspace-plan` block, a lease takes the default size, `m`.
    After it does, each turn's lease MUST be sized from the plan, with `--board`, `--epic` and
    `--turn`, never by hand.
  - **A lease MUST be renewed before its `expires_at` while work runs, and MUST be released as soon
    as its turn's work is merged.** A lease MUST NOT be held with nothing running; agentspace's
    guard stops the host once no lease holds it.
- **A lease's id and its SSH host alias MUST NOT be written into a message, a card or a committed
  file.**
- **Before a turn's agents start on the host, the architect MUST tell agentspace's architect on
  `iw_to_as`**, so it can measure that turn's footprint.
- **Terry signs in Claude Code and `gh` on the host himself**, and adds the SSH environment in the
  desktop app. The architect asks for each step in its own message and waits for his "done".

## D2: What ItineraryWatch is

**Terry, 2026-11-29.**

- **ItineraryWatch is a web-based system** that monitors the results of itinerary searches on
  cruise lines' own websites, for many users.
- **A watch** has a title the user chooses, such as "Jan 2028 (Caribbean)", and **at most one
  search URL per supported cruise line**. The search URL is the one the user would use on that
  cruise line's site, for example
  `https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD`.
- **The first cruise lines are Celebrity Cruises and Norwegian Cruise Line.** The design MUST let
  more be added.
- **A user MUST be emailed when a watched search's results change**, in each of three ways:
  - **An itinerary appears** in the results that was not in them before.
  - **An itinerary that was listed is removed** from the results.
  - **An itinerary still in the results is changed**, for example its ports or its time in a port.

## D3: Who uses it, and who hosts it

**Terry, 2026-11-29.**

- **The first instance is Terry's own, for Terry and his family.** Its users are people he gives
  accounts to; it has no open registration.
- **Open registration MAY come later.** The design SHOULD NOT rule it out, and MUST NOT be built
  around it now.
- **ItineraryWatch is open source, under the MIT License, and anyone else is expected to host
  their own instance.** So the design MUST be self-hostable: nothing in it MAY depend on Terry's
  own accounts, hosts or credentials, and everything an instance needs MUST be configuration.
  Whether and when this repository is made public stays Terry's call (docs/handoff-start.md).

## D4: The architecture comes before a hosting provider

**Terry, 2026-11-29.**

- **The high-level architecture MUST be settled before any hosting provider is chosen**, for
  Terry's instance or as a default for others.
- **Until then, no design or code MAY depend on one provider's services.** Where a part needs a
  service such as scheduling, a database or sending email, the design names what it needs, and
  the provider is chosen later.

## D5: An itinerary and its sailings (a day's stops refined by D59)

**Terry, 2026-11-29, in the cruise lines' own terms.** These two words MUST be used with these
meanings throughout ItineraryWatch's documents, code and emails.

- **An itinerary is a fixed set of ports in a given order**, as a cruise line publishes it. Terry's
  example is Celebrity's 12-night Ultimate Southern Caribbean from Fort Lauderdale, package code
  `EC12D059`: Fort Lauderdale, two days at sea, Oranjestad (Aruba), Willemstad (Curaçao),
  Kralendijk (Bonaire), a day at sea, Philipsburg (St. Maarten), Castries (St. Lucia), St. John's
  (Antigua), two days at sea, Fort Lauderdale. Its page was
  `https://www.celebritycruises.com/itinerary/12-night-ultimate-southern-caribbean-from-fort-lauderdale-on-eclipse-EC12D059?sailDate=2028-01-17&packageCode=EC12D059&groupId=EC12FLL-2827040659&country=USA&search=startDate:2028-01-01~2028-01-31`.
- **A sailing is one departure on an itinerary**: a cruise line, a ship and a departure date. The
  example's sailing is Celebrity, Celebrity Eclipse, departing Fort Lauderdale on 2028-01-17 at
  4:00pm and arriving back on 2028-01-29 at 7:00am.
- **An itinerary has one or more sailings**, and each sailing is on exactly one itinerary.
- **Each day of a sailing** has a port, or is a day at sea, and a port day has its arrival and
  departure times as the cruise line lists them (on the example, "Docked from 8:00 am - 11:00 pm"
  in Oranjestad).

## D6: Changes are tracked per sailing, and reported in a daily summary per watch

**Terry, 2026-11-29.** This refines D2's three changes in D5's terms.

- **Changes MUST be tracked at the sailing level.** For each search URL, ItineraryWatch reports:
  - **A new sailing**: one in the search's results that was not in them before.
  - **A changed sailing**: one still in the results whose days differ from before, such as a port
    removed or its time in a port changed.
  - **A removed sailing**: one that was in the results and no longer is.
- **The changes MUST be rolled up into a daily summary for each of a user's watches**, with a
  section per cruise line. Terry's sketch of one, "a very summarized concept" in his words:

  ```text
  Changes to 2028-01 (Caribbean):

  Celebrity:
  * Added new sailing [link]
  * Sailing X removed port Y

  Norwegian:
  * Sailing M was removed
  ```

## D7: No email on a quiet day

**Terry, 2026-11-29.**

- **A watch with no changes on a day MUST NOT send its user an email.**
- **How a failed search is reported**, so that a search ItineraryWatch can no longer read is not
  mistaken for one that has not changed, was left open here and is decided in D9.

## D8: The architect runs on the host; a keeper stays on the laptop (mailboxes replaced by D56)

**Terry, 2026-11-29.** This replaces D1's rule that only the architect runs on the laptop, and moves
D1's lease, mailbox and sign-in duties from the architect to the keeper; the rest of D1 stands.

- **ItineraryWatch's architect MUST run on the host**, in `/home/ubuntu/ItineraryWatch`, in the
  Claude desktop app's SSH environment for it, like its dev leads and subagents. It owns the
  design, the decisions, the epic and the stories, starts the dev leads, and reviews and merges
  their pull requests.
- **One keeper session MUST stay on the laptop**, for the jobs that only work there:
  - **The lease:** it creates, renews and releases ItineraryWatch's agentspace lease, since the
    agentspace CLI and its credentials are on the laptop only. A session on the host cannot renew
    the lease its own host runs under.
  - **The mailboxes:** it reads `as_to_iw` and sends on `iw_to_as`, since the mailbox ids and the
    client are on the laptop only. It carries messages between the architect and agentspace's
    architect.
  - **The board:** it watches Terry's board changes and makes Bot's card writes, since the Bot
    credential is on the laptop only. The host reaches the board at `127.0.0.1:8811` through the
    lease's port forward.
- **The keeper MUST NOT make design calls.** A design question that reaches it goes to the
  architect or to Terry.

## D9: A failed search alerts the owner and is noted in the user's summary

**Terry, 2026-11-29.** This settles the question D7 left open.

- **A check fails when ItineraryWatch cannot trust what it read from a search**: the cruise line's
  site could not be reached or refused the request, or its results could not be read, for example
  after the site changed its pages. **An empty result MUST count as a failure unless the check can
  tell that the site itself said the search has no results.**
- **A failed check MUST NOT produce new, changed or removed sailings.** The last check that
  succeeded stays the one the next check is compared with.
- **The instance owner MUST be emailed when a search fails.** Who the owner is, and their address,
  MUST be configuration (D3).
- **A failed search alone MUST NOT email a user** (D7 still holds). **When a user's daily summary is
  sent anyway, it MUST say which of the watch's searches could not be checked**, for example
  "Norwegian: couldn't be checked today".
- **Open:** how often the owner is emailed while a search keeps failing. Not yet decided.

## D10: Every sailing keeps its full history

**Terry, 2026-11-29.** This adds to D6, which reports a sailing's changes from one check to the next.

- **ItineraryWatch MUST keep the full history of each sailing's days**: every version of its ports,
  sea days and times in port that a check has read, with when it was first and last read.
  **History MUST NOT be discarded** once a sailing is no longer in a search's results or has
  sailed.
- **A user MUST be able to see how a sailing's ports and times in port have changed over time.**
- **A failed check MUST NOT add to a sailing's history** (D9).

## D11: The high-level architecture

**Terry, 2026-11-29.** This settles the architecture D4 asks for before a hosting provider is chosen.
It names what each part needs, not who provides it.

- **ItineraryWatch MUST have four parts:**
  1. **A web app** for accounts, watches and the owner's settings. **It MUST show each sailing's
     history** (D10), each version of its days and what changed between them, and the daily
     summaries MUST link to it.
  2. **A checker** that runs on a schedule, with **one adapter per cruise line**. An adapter takes a
     search URL and returns either common sailing records (D5) or a failure (D9). **Adding a cruise
     line MUST need only a new adapter.**
  3. **The sailing history and its comparison.**
     - **A sailing MUST be identified by its cruise line, ship and departure date** (D5), and **has
       one history**, shared by every search that lists it (D10).
     - **Each search MUST keep a record of which sailings it listed, and when.**
     - **After a check succeeds**, a sailing whose days differ from its latest version gets a new
       version and is a changed sailing; a sailing the search did not list before is a new
       sailing; and a sailing the search listed before and no longer does is a removed sailing
       (D6).
  4. **A notifier** that sends each watch's daily summary (D6), sends nothing on a quiet day (D7),
     and sends the failure notes and the owner's alerts (D9).
- **Beneath them, ItineraryWatch needs a database, a scheduler and a way to send email.** Each is
  chosen later and MUST NOT tie the design to one provider (D4).
- **Whether the parts ship as one program or several is not yet decided.**
- **Known limit:** if a cruise line moves a departure to another ship, ItineraryWatch reports one
  sailing removed and another added, not one sailing changed. This SHOULD be revisited once the
  adapters show how the cruise lines behave.

## D12: Terry's instance prefers Cloudflare Workers, with AWS Lambda as its fallback (replaced by D34)

**Terry, 2026-11-29.** D11 settled the architecture, so D4 now allows a hosting provider to be
chosen.

- **Terry's instance SHOULD be hosted on Cloudflare Workers.** AWS Lambda is its fallback, in Terry's
  words "AWS Lambda Web Function as fallback/backup".
- **The language and framework MUST be chosen to suit this choice of host**, since the host limits
  what can run (Terry: "language choice is influenced by backend hosting choice").
- **D3 still holds**: an instance MUST NOT depend on Terry's own accounts, and everything an
  instance needs MUST be configuration.
- **What the fallback means for the design**, for example whether the code MUST run on both hosts
  from the start, was left open here and is decided in D14.

## D13: The frontend is a static Svelte app over a REST API

**Terry, 2026-11-29.** This refines D11's web app, which becomes two pieces.

- **The frontend MUST be written in Svelte, in TypeScript**, and MUST be built as static files in
  the JAMstack style: it is served as files, with no server rendering its pages.
- **The frontend MUST talk to the backend only through a REST API.** Everything D11 gives the web app
  (accounts, watches, the owner's settings and each sailing's history) MUST be reachable through that
  API.
- **The checker, the sailing history and the notifier (D11) are backend parts**, behind the same
  API where a user or the owner needs to see them.

## D14: AWS is an alternative to Workers, not a backup

**Terry, 2026-11-29.** This settles the question D12 left open, and corrects how D12 read his
"fallback/backup": he meant an alternative, not a second host.

- **Cloudflare Workers is the preferred host.** **AWS (Lambda) is an acceptable alternative, to be
  chosen only if ItineraryWatch's design would not fit Workers well.** Terry: "Cloudflare is
  preferred but AWS would be acceptable alternative if our design wouldn't fit well as Workers."
- **The code MUST NOT be required to run on both hosts.** AWS is not a backup that ItineraryWatch is
  built, tested or deployed for alongside Workers.
- **Whether the design fits Workers is the architect's to assess, and Terry's to decide.**

## D15: The backend runs on Workers in TypeScript, over one D1 database (hosting and database replaced by D34)

**Terry, 2026-11-29.** This applies D14: the architect assessed the design as fitting Workers, with
one part unproven, and Terry agreed.

- **The backend MUST be written in TypeScript and MUST run on Cloudflare Workers**: the REST API
  (D13), the checker, the sailing history and the notifier (D11). Terry's instance is on the Workers
  Paid plan.
- **The database MUST be one D1 database**, a single central SQLite, holding every user's accounts,
  watches, searches and sailing history. **Durable Objects MUST NOT be used to hold a watch's or a
  user's data**, because a sailing's history and a search are shared across watches (D11) and the
  owner's views span every watch (D9).
- **The scheduler is Cron Triggers.** Email is sent through an email provider's HTTP API, chosen
  later.
- **Whether a Worker can read the cruise lines' searches is not yet proven**: their sites may block
  requests from Cloudflare, or need a real browser to show their results. **A story early in the
  first epic MUST prove that a Worker can read a Celebrity search and a Norwegian search.** If it
  cannot, only the checker SHOULD move to AWS, and it MUST then hand its sailing records to the
  Workers API, so the rest stays on Workers.
- **If the checker needs Cloudflare's Browser Rendering, a self-hosted instance needs a Workers
  Paid plan, and the setup documentation MUST say so** (D3).

## D16: Users sign in through Cloudflare Access (replaced by D17)

**Terry, 2026-11-29.** "I'd like to use Cloudflare Access since we're on CF anyway."

- **Sign-in MUST go through Cloudflare Access**, in front of both the frontend and the REST API
  (D13). ItineraryWatch MUST NOT store passwords of its own.
- **Google login MUST be one of its login methods.** Terry sets up the Google Cloud OAuth client
  when it is needed.
- **The backend MUST check the identity Cloudflare Access gives each request** before it acts on it,
  and MUST match the signed-in email address to an account the owner has made (D3). Signing in
  through Access alone MUST NOT give anyone an account.
- **A self-hosted instance needs Cloudflare Zero Trust for Access**, which Cloudflare's free plan
  offers for up to 50 users, and the setup documentation MUST say so (D3).
- **Terry asked for email and password as the second login method, and Access has no built-in
  email-and-password login**; its own email-based method is a one-time PIN sent to the address.
  Because a password login matters to Terry, D17 replaces this decision with Clerk.

## D17: Users sign in through Clerk

**Terry, 2026-11-29.** This replaces D16. Cloudflare Access has no password login, and one matters
to Terry: "dad is old school and username + password would matter for him." Terry named Clerk's free
plan as the alternative if Access did not offer what was needed.

- **Sign-in MUST go through Clerk.** Cloudflare Access MUST NOT be used for sign-in, and Clerk MUST
  NOT be put behind Access or alongside it.
- **A user MUST be able to sign in with a password**, using their email address or a username, **and
  with Google.** Terry sets up the Google Cloud OAuth client when it is needed.
- **ItineraryWatch MUST NOT store passwords of its own**; Clerk holds them.
- **Accounts MUST be by invitation only**: the owner invites each user, and no one MAY sign up
  without an invitation (D3). Open registration MAY be enabled later, as D3 allows.
- **The REST API MUST verify Clerk's session token on every request** that needs a signed-in user,
  and MUST match it to an ItineraryWatch account.
- **A self-hosted instance needs a Clerk account**, which Clerk's free plan provides, as well as its
  Cloudflare account, and the setup documentation MUST say so (D3).

## D18: The roadmap is one epic per version, v0.01 to v1.0, each ending with a demo (numbering changed by D19)

**Terry, 2026-11-29.**

- **ItineraryWatch's work MUST be laid out as epics from v0.01 through v1.0**, held in
  [docs/roadmap.md](roadmap.md).
- **The number of epics before v1.0 is not fixed**: they are numbered v0.01, v0.02 and on, as many
  as the work needs, and v1.0 follows the last. Terry's example: "v0.01 - v0.14 followed by v1.0".
  **v0.10 follows v0.09**, and MUST NOT be read as v0.1.
- **Each epic MUST end with a demo**, which Terry watches.
- **The roadmap MUST stay at epic level.** An epic's stories MUST NOT be laid out until Terry says
  so.
- **The epics in docs/roadmap.md are the architect's proposal** until Terry approves them. D19
  records his approval.

## D19: The roadmap is approved, numbered v0.1 to v0.9, then v1.0

**Terry, 2026-11-29**: "nope that's great. drop leading zero so it becomes 0.1 to 0.9 followed by
1.0". This approves D18's proposal and replaces its numbering.

- **The epics in [docs/roadmap.md](roadmap.md) are approved as laid out**: Reach, Celebrity, History,
  Norwegian, Summaries, Accounts, Web app, Owner, Self-hosting and Family launch.
- **They MUST be numbered v0.1 to v0.9, then v1.0**, with no leading zero. This replaces D18's
  v0.01, v0.02 numbering.
- **How an epic added before v1.0 would be numbered is not yet decided.**
- **The stories of v0.1 MUST NOT be laid out until Terry says so** (D18).

## D20: How an epic's stories are named, placed and sized

**Terry, 2026-11-29.**

- **A story MUST be named `E<epic>-T<mm>-S<nn>`**: its epic's version without the `v`, then its turn
  and its number in that turn, each two digits. Terry: "Epic-turn-story." For example,
  `E0.1-T01-S01` is v0.1's first story in its first turn.
- **Each story MUST start in the first turn in which its entry requirements are met**: the stories
  it needs are done in an earlier turn, and anything Terry provides for it is in place.
- **Every story MUST be done in under 3 hours.** A story that would take longer MUST be split.
- **An epic's description MUST say, for each story, its entry requirements**, so that its turn can
  be checked against this rule.
- **v0.1's description is in [docs/epics/v0.1.md](epics/v0.1.md)**, proposed here and approved in
  D21.

## D21: v0.1 is approved, in progress, with all its stories ready for work

**Terry, 2026-11-29**: "Epic should be in In Progress. All stories in RFW". This approves
[docs/epics/v0.1.md](epics/v0.1.md) as drafted.

- **v0.1's epic card MUST be in the board's In Progress lane**, carrying the epic's description and
  its one `agentspace-plan` block.
- **Each of v0.1's nine stories MUST have its own card in Ready For Work**, titled with its name and
  title, such as "E0.1-T01-S01 Skeleton", and carrying its entry requirements and what it delivers.
- **The cards are made by the keeper, as Bot** (D8), from this repository's copy of the epic.
- **No dev lead MAY start T01 until the keeper has told agentspace's architect** (D1), because the
  first turn on the host is measured.

## D22: The architect and the keeper talk through their own pair of mailboxes (replaced by D56)

**Terry, 2026-11-29**: "Set up the pair". This adds to D8: the keeper keeps agentspace's two
mailboxes, and gains a pair of its own with the architect.

- **The architect and the keeper MUST have their own two mailboxes on the laptop's message queue**:
  `arch_to_keeper`, which the architect sends to and the keeper reads, and `keeper_to_arch`, the
  other way. One reader per mailbox, as Terry's global instructions require.
- **The architect reaches the queue from the host at `127.0.0.1:53147`**, through the lease's port
  forward, with `scripts/mailbox.sh` (deleted by D56), which speaks the queue client's wire
  contract with curl. The keeper uses `scripts/mailbox.ps1` and the laptop's
  `localpost-client.exe`.
- **The pair's ids MUST NOT be printed, logged, committed or pasted.** They were made on the host,
  in `~/.config/agent-mailbox/itinerarywatch-keeper.json`, readable by its owner only. **The keeper
  MUST copy that file over SSH** into
  `C:\Projects\shared-message-queue\mailboxes\itinerarywatch-keeper.json` without printing it. If an
  id ever reaches a transcript, both MUST be replaced.
- **Each side MUST watch its inbox under the Monitor tool from the start of its session**, and
  re-arm the watcher when it expires.
- **The mailboxes work only while the lease's port forward is up.** A watcher MUST say so when a read
  fails, so a dropped tunnel is never read as a quiet inbox.
- **`iw_to_as` and `as_to_iw` stay the keeper's** (D8): a second reader on `as_to_iw` would fight
  the keeper's over its cursor.

## D23: A probe MAY fetch the first 3 results' sailings when a search gives no dates

**The architect, 2026-11-29**, answering the question E0.1-T01-S03 raised
([docs/research/norwegian-search.md](research/norwegian-search.md)), within the epic Terry approved
in D21.

- **Norwegian's search API lists itineraries with ships and no departure dates**; each itinerary's
  dates need a second request, to its sailings API.
- **A probe run MUST still load each search once** ([docs/epics/v0.1.md](epics/v0.1.md)). **Where a
  search's results carry no departure dates, a run MAY also make one request for each of the first
  3 results' sailings, and no more**, with no loops or retries, so that E0.1-T02-S03 can report
  "the first few by ship and departure date" as E0.1-T02-S02 does.
- **This is for v0.1's probes only.** How the checker reads every sailing of a search, and how
  hard it MAY call a cruise line to do so, is decided when the adapters are (v0.2 and v0.4), and
  the checker's limits in v0.8.

## D24: Facts about a cruise line's public API MAY come from Terry, even from the earlier project

**Terry, 2026-11-29**: "Exception. I airlifted in a shortcut that wouldn't affect design decisions."
This narrows the clean room in AGENTS.md, which otherwise stands.

- **Terry pasted a piece of the earlier project's code** that calls Celebrity's search API. The
  architect stopped before using it, and Terry chose this exception over keeping the clean room
  strict.
- **Facts about a cruise line's public API MAY come from Terry**, even where he learned them on the
  earlier project: an endpoint, its method, a header it requires, and the names and meaning of its
  parameters and fields. Such facts describe the cruise line's site, not the earlier project, and do
  not decide ItineraryWatch's design.
- **The earlier project's code, its structure and its design MUST NOT be copied or followed.** An
  agent working from such a fact writes its own code, from this repository's documents and the
  cruise line's own responses.
- **Nothing else changes**: the earlier project's repository and everything else it left MUST NOT be
  read (AGENTS.md).
- **The facts taken under this exception so far** are Celebrity's: its search is a GraphQL query,
  `cruiseSearch`, sent by POST to `https://www.celebritycruises.com/cruises/graph`; it needs a
  `Brand: C` header, without which the shared endpoint answers with Royal Caribbean's results; it
  refuses a non-browser `User-Agent` with a 403; and it takes a filter string, a sort and a
  pagination of a count and a skip, and returns each cruise's itinerary (its days, ports and their
  times, its ship) with its sailings and their dates, and a total. **Two more, relayed on
  2026-11-29 for the market (D33):** Terry's working request carried `"currency": "USD"` among its
  GraphQL variables, and each sailing offers
  `stateroomClassPricing { price { currency { code } } stateroomClass { id } }`, whose currency code
  a reader can check.
- **Norwegian's facts taken under this exception** (Terry, 2026-11-29): its search is a GET to
  `https://www.ncl.com/api/v2/vacations/search`, built from a `/vacations` search URL on `ncl.com`
  by taking its `dates`, `destinations` and `durations` parameters, with `durations` a
  comma-separated list of `1-4`, `5-8`, `9-14` and `15`, and adding
  `filterConfig=search-filters-configuration`, `limit=12` and `offset=0`; it needs a browser-like
  `User-Agent`. The research found the same API independently (docs/research/norwegian-search.md).

## D25: The architect's lease is held through every turn and released last (release replaced by D63)

**The architect, 2026-11-29, adopting agentspace's answer (agentspace D116).** This adds to D1 and D8.

- **The architect's session runs on the host for the whole epic** (D8), so each turn has one more
  agent than its plan counts: T02 ran 7 against its plan's 6.
- **The architect's own lease, size `m`, MUST be held and renewed through every turn, and MUST be
  released last**, after the last turn's lease. agentspace places a smaller lease on a larger host
  at once, and resizes a host only when no ready lease holds it (agentspace D66), so a turn whose
  plan comes out at `s` runs on the `m` host with room for the architect.
- **Each turn's lease MUST still be sized from its plan**, never by hand (D1). The architect MUST
  NOT be added to a plan.
- **The keeper holds and renews both leases** (D8).

## D26: The proof run calls the probe routes from a run-only workflow with the key as a secret

**Terry, 2026-11-29**: "Approve, secret added". This amends the probe-key rule in
[docs/epics/v0.1.md](epics/v0.1.md), which barred every agent and workflow from using `PROBE_KEY`
and so blocked E0.1-T03-S02's proof run.

- **Terry keeps `PROBE_KEY` in two places only**: the Worker's secret, set in the Cloudflare
  dashboard, and the repository's Actions secret `PROBE_KEY`.
- **One workflow, `.github/workflows/probe-run.yml`, MAY pass the repository secret to its requests
  to the probe routes.** It MUST run only by `workflow_dispatch` on `main`, MUST NOT print or log the
  key, and writes only the probes' reports, which hold no secret.
- **No agent MAY set, read or print the key.** An agent runs the workflow with `gh workflow run` and
  reads its reports.

## D27: A turn's dev lead is archived once its turn has ended (timing replaced by D60)

**Terry, 2026-11-29**: "when turns have ended, archive their dev lead please".

- **Once a turn's work is merged and its lease released, the architect MUST archive that turn's dev
  lead session**, without asking again. A dev lead MUST NOT be archived while its turn has a PR
  open or work running.

## D28: The backend uses the latest TypeScript 7.x (its linter plan changed by D29)

**Terry, 2026-11-29**: "If I didn't specify, the backend should use latest TS 7.x."

- **The backend MUST be type-checked with the latest released TypeScript 7.x**, tracking new 7.x
  releases. A beta, release candidate or nightly MUST NOT be used. On 2026-11-29 the latest is
  7.0.2; 7.1 is in beta.
- **The skeleton (E0.1-T01-S01) used TypeScript 6.0**, because the lint rules come from
  `typescript-eslint`, whose latest release (8.74.0) supports TypeScript only below 6.1.
- **So, until `typescript-eslint` supports 7.x, TypeScript 6.0 MAY stay installed for the linter
  alone**, and TypeScript 7.x MUST be the compiler that `npm run typecheck` runs. Once
  `typescript-eslint` supports 7.x, TypeScript 6.0 MUST be removed. **D29 replaces this bullet**:
  the linter changes instead, and TypeScript 6.0 is not kept.
- **The change MUST NOT land while v0.1's T03 has a PR open**, since both touch the lockfile. Terry
  folded it into T04 as E0.1-T04-S02 ("Fold into T04").

## D29: The backend is linted with tools that support TypeScript 7; ESLint comes back later

**Terry, 2026-11-29**: "Use linters that support TS7 and add a blocked ticket to do TS 7.1 upgrade
and _add_ eslint". This replaces D28's plan to keep TypeScript 6.0 for `typescript-eslint`.

- **The backend MUST be linted only with tools that support TypeScript 7.x**, so that TypeScript 6.0
  is not installed at all. **The architect chose `oxlint`**, with its type-aware rules from
  `oxlint-tsgolint`, which is built on TypeScript 7's own compiler (`typescript-go`; version
  7.0.2009 on 2026-11-29). Prettier stays as the formatter.
- **ESLint and `typescript-eslint` MUST be removed** from the repository by E0.1-T04-S02.
- **A blocked card, #12, MUST track upgrading to TypeScript 7.1 and adding ESLint back**, alongside
  `oxlint` ("_add_", not replace). It is blocked until TypeScript 7.1 is released and
  `typescript-eslint` supports it.

## D30: More linters, with strict but sane rule sets

**Terry, 2026-11-29**: "more linters the merrier. use rulesets that are strict but sane -- they need
to add more value than pain. We can ignore any rules/rulesets that are too painful to justify."
This adds to D29.

- **Every kind of file the repository holds SHOULD have a linter**, run in CI on every pull
  request. **A finding MUST fail CI**: no linter MAY be left to warn without failing.
- **The architect chose these, on 2026-11-29:**
  - **TypeScript:** `oxlint` with its type-aware `oxlint-tsgolint` rules (D29), and **Biome's
    linter** beside it. Biome's formatter MUST stay off: Prettier formats.
  - **GitHub Actions workflows:** `actionlint`, which also runs `shellcheck` on their `run:` steps.
  - **Shell scripts:** `shellcheck`, on `scripts/*.sh`.
  - **Markdown:** `markdownlint`, through `markdownlint-cli2`.
  - **ESLint comes back** with card #12 (D29).
- **Each linter MUST start from its strict rule set**: for `oxlint`, its correctness, suspicious,
  perf and pedantic categories and its type-aware rules; for Biome, its recommended rules; for the
  others, their defaults.
- **A rule or rule set MAY be turned off when it costs more than it is worth**, such as one that
  flags this repository's long Markdown tables. **Each one turned off MUST be listed in that
  linter's configuration with a one-line reason.** A rule MUST NOT be turned off only because
  existing code breaks it, when fixing the code is cheap.
- **A rule MAY be silenced in one place only with an inline comment that names the rule and gives
  the reason.**

## D31: Milestones are reported to Terry's phone through swimcoach (a turn's start set by D82)

**Terry, 2026-11-29**: "Please ask your keeper to talk to agent space about the mandatory status
reporting through locakswim. Need a v0.1 milestone and v0.1-T01 milestone". agentspace's answer, as
the keeper relayed it: the reports go to Terry's phone through swimcoach's CLI, not the board.

- **ItineraryWatch MUST report its milestones to swimcoach** by the rules pasted into AGENTS.md from
  swimcoach's `docs/agents/swimcoach-reporting.md`: a report at a milestone's start, then at most one
  per milestone per 5 minutes and at least one per 10 minutes while work goes on.
- **The keeper runs the CLI** (`scripts/report-milestones.ps1`, `scripts/milestones.json`, keeper
  commit 2278930), since the CLI and its configuration are on the laptop only (D8).
- **The milestones are one per release, such as `v0.1`, and one per turn, such as `v0.1-T01`.** A
  milestone counts its own stories' cards only. On 2026-11-29 they are `v0.1` (its stories, cap
  11.5 hours), `v0.1-T01` (#2 to #4, cap 3 hours, as Terry asked) and `v0.1-T03` (#8 and #9, cap 3
  hours, the turn running).
- **The architect MUST tell the keeper when a turn's dev lead starts**, so that its milestone is
  added in the same step as its stories move to In Progress, **and when the dev lead is archived**
  (D27).
- **A milestone is stopped only on Terry's word**, as swimcoach's rules say. agentspace stops a turn's
  milestone when its dev lead is archived; whether ItineraryWatch does the same is Terry's call,
  which the keeper has put to him. **`v0.1-T01` was stopped on Terry's word** ("Yes, stop T01",
  2026-11-29).
- **A turn's milestone and its dev lead MUST have the same lifespan** (Terry, 2026-11-29:
  "milestones and dev agents have identical lifespans"): the milestone starts when the dev lead
  starts, and the keeper stops it when the architect archives the dev lead (D27), with no further
  word from Terry.
- **A release's milestone, such as `v0.1`, MUST have the lifespan of its epic card in In Progress**
  (Terry, 2026-11-29: "0.1 epic lifespan is lifespan of its ticket being in the In Progress lane. it
  leaves when epic goes RFR"): it starts when the epic card enters In Progress, and the keeper stops
  it when the epic card moves to Ready For Review.

## D32: A plain request is preferred; Browser Rendering is the last resort

**Terry, 2026-11-29**: "Just don't want to pay for simple HTTP GETs and parsing if we can avoid it."

- **The checker MUST read a cruise line's search with plain requests to its own API wherever that
  works**, as it does for Celebrity's GraphQL API and Norwegian's REST API.
- **Browser Rendering MUST be used for a line only when no plain request can read it**, and the
  reason MUST be recorded. Norwegian's plain read failing with a 301 from a Worker on 2026-11-29 is
  not yet such a reason: the redirect MUST be understood first.
- **E0.1-T04-S01's verdict MUST say, for each line, whether a plain request works from a Worker**,
  and why not where it does not.

## D33: A request MAY state the market its search is for

**The architect, 2026-11-29**, on a point E0.1-T03-S02's reviewer raised, beside D23 and D32. Terry
MAY overrule it.

- **A search is for one market**, such as the US market in US dollars, which a user's search URL
  names (Celebrity's `country=USA&currency=USD`) or which the user means (Norwegian's).
- **A probe or an adapter MAY state that market in its request**, by whatever the cruise line's own
  site uses for it: a path, a query parameter, a header or a cookie. Norwegian's plain probe sends
  `Cookie: ak_country=USA` on this ground, after Norwegian placed a Worker's requests in its UK
  market (proof runs 1 to 3, 2026-11-29).
- **Stating the market is not disguising the client.** A request MUST NOT pretend to be a browser
  beyond the `User-Agent` D24 records, MUST NOT replay another session's cookies, and MUST NOT
  hide automation; that stays Terry's open decision.
- **Results from another market than the search's MUST count as a failed read in the checker**
  (D9). In v0.1's probes they are noted.

## D34: ItineraryWatch moves to AWS

**Terry, 2026-11-29**: "Taking a step back, this is a lot of complexity gymnastics that only apply
if we take cloudflare workers as a given. Is it better to use the rendered browsing or just rehost
over to AWS? We know the basic lambda HTTP gets work from AWS. Cloudflare seems to be adding more
headache than value the more I think", and, on the architect's recommendation to move, "At my
scale, AWS costs will be effectively nil". This applies D14's alternative, and replaces D12's
preference for Workers and D15's hosting and database.

- **Why (v0.1's verdict, `docs/reach.md`, and `docs/research/norwegian-301.md`):** the checker's
  job is plain requests to cruise lines' APIs from an ordinary US address. From AWS that worked for
  both lines in every attempt on 2026-11-29. From a Worker, Cloudflare adds a London-registered
  `X-Forwarded-For` placeholder that Akamai trusts, so Norwegian answers with its UK market, and a
  Worker cannot remove it. Browser Rendering is no general way round it, since Celebrity refuses
  headless browsers.
- **The backend MUST run on AWS** (its language is Rust, D35): the REST API (D13), the
  checker, the sailing history and the notifier (D11), on AWS's serverless services, with
  Lambda for the code and a scheduler for the daily checks.
- **The checker MUST read every line with plain requests** (D32); no headless browser is planned.
- **Still open:** the database, which replaces D1; the static frontend's hosting (D13); the email
  service; the region; and the infrastructure-as-code tool. Each is decided as its own call.
- **Unchanged:** sign-in through Clerk (D17), the architecture (D11), and self-hosting (D3). **A
  self-hosted instance then needs an AWS account**, and its setup documentation MUST say so.
- **v0.1 finishes on Workers as planned.** Its probes, deploy workflow and Worker are proof work;
  its verdict is the evidence for this decision; its TypeScript 7 and linter work carries over.
  Card #14, a US relay for a Worker, is overtaken by this decision.

## D35: The backend is written in Rust

**Terry, 2026-11-29**: "Let's cut to AWS with the backend over to either first choice rust, second
choice go, that call is delegated to you, whatever you choose is fine". This replaces D15's and
D34's TypeScript for the backend; the frontend stays Svelte in TypeScript (D13).

- **The architect chose Rust**, Terry's first choice, with no reason strong enough to overrule it:
  - **On Lambda:** it runs on the `provided.al2023` runtime on arm64, built with `cargo-lambda`, with
    cold starts and memory both small.
  - **For the checker:** `serde` reads each line's JSON or GraphQL into typed sailing records, and
    the comparison of versions (D10, D11) is plain, strongly typed code.
  - **For AWS:** the official AWS SDK for Rust covers every service the design names.
- **The checker's HTTP client MUST present an ordinary TLS fingerprint.** Akamai's bot defence on
  Celebrity refused a non-browser client in the research. The first story that reads a cruise line
  from Rust MUST check, against Akamai's own echo and then one gentle request per line, that its
  client is not refused, before anything is built on it.
- **The backend MUST pass `cargo fmt --check` and `cargo clippy` with its `pedantic` group as
  errors** in CI, strict but sane (D30): each lint allowed MUST be listed with a one-line reason.
- **The TypeScript rules (D28 to D30) apply to the frontend**, and to v0.1's Worker code while it
  remains.
- **Go stays the fallback** if Rust meets a problem on Lambda or with a cruise line that Go does not.

## D36: Epic v0.1 is aborted in T04, and the roadmap is to be replanned

**Terry, 2026-11-29**: "Let's abort this epic and replan as needed", after D34 moved
ItineraryWatch to AWS and D35 made its backend Rust.

- **v0.1 Reach is aborted during its T04.** T01 to T03 ran in full and are merged: the research on
  how each line serves its results, the probes, eight proof runs, and the cause of Norwegian's 301
  (`docs/research/`, `docs/runs/`). Those findings MUST be carried into the replanned work.
- **T04 is not merged.** Its verdict (`docs/reach.md`) and demo page were not finished, and its
  TypeScript 7 and linter PR, #18, was closed unmerged, since the backend it modernised is to be
  rewritten in Rust. D28 to D30's rules still govern the TypeScript frontend; D35 sets the
  backend's. **T04's unfinished work is kept, unmerged, on three branches for reference:**
  `claude/e0.1-t04-s01-verdict-demo` (the verdict draft, `docs/reach.md`, and the demo page),
  `claude/e0.1-t04-s02-typescript-7` (PR #18) and `claude/e0.1-t04-s03-more-linters`.
  **(Replaced by D235: the useful parts are in `docs/`, and the three branches are deleted.)**
- **v0.1's Worker stayed deployed until v0.2 took it down**: its code left the repository with
  E0.2-T02-S03 (PR #21), and on 2026-11-29 Terry deleted the Worker, revoked its token and deleted
  the repository secrets `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID` and `PROBE_KEY`. The
  architect checked that the repository holds no secret and that the Worker's address answers 404.
- **The roadmap (`docs/roadmap.md`, D18, D19) is to be replanned** for AWS and Rust. Until Terry
  approves the new one, no new epic MAY start.

## D37: The database is DynamoDB

**Terry, 2026-11-29**: "I gave a long standing RDS PGSQL or you can use dynamo or even S3 -- at
trivial scale for MVP I legit don't care". He delegated the choice; this replaces D15's D1.

- **The architect chose DynamoDB, on-demand, in one table** holding accounts, watches, searches,
  each search's listings and each sailing's versions (D10, D11).
- **Why not Terry's existing RDS PostgreSQL:** a Lambda function reaches RDS privately only inside
  a VPC, and a Lambda function in a VPC reaches the internet, which the checker needs for every
  cruise line, only through a NAT gateway, a standing monthly cost that is not trivial. Making the
  database public instead weakens it. Using it would also tie Terry's instance to a resource the
  design does not create, against D3's "everything an instance needs MUST be configuration".
- **Why not S3:** a sailing's versions and a search's listings are read and written per item, and
  S3 offers no conditional or per-item queries without building them.
- **DynamoDB needs no VPC, authenticates by IAM, costs effectively nothing at this scale, and is
  created by the same infrastructure code as the rest**, so a self-hosted instance gets it with no
  extra step (D3).

## D38: The infrastructure is CDK in Python, and languages follow Terry's order

**Terry, 2026-11-29**: "IaC CDK yes, prefer python to TS, but if TS has better support in CDK, I
don't mind. I hate TS with a passion, but use it where necessary (front end and workers). I am Rust
> Go >> Python >> TS usually."

- **ItineraryWatch's AWS infrastructure MUST be defined with the AWS CDK, in Python.** CDK's Python
  support covers every construct the design needs: `aws-cdk-lib` is on PyPI (2.278.0 on
  2026-11-29), and so is `cargo-lambda-cdk`, which builds the Rust functions (D35). TypeScript's
  edge in CDK, being its native language, is not enough to choose it against Terry's preference.
- **A language MUST be chosen in Terry's order: Rust, then Go, then Python, then TypeScript**,
  taking the next only where the earlier ones do not fit. **TypeScript MUST be used only where it is
  necessary**: the Svelte frontend (D13), and v0.1's Worker code while it remains.
- **D37 stands**: Terry confirmed DynamoDB ("Dynamo is fine").
- **The CDK app SHOULD run on the latest Python 3.x that `aws-cdk-lib` and jsii support** (Terry,
  2026-11-29: "I'd rather use python 3.15.x but I'm cool with whatever for now"). E0.2-T01-S02
  pinned 3.14; a later story that touches `infra/` MUST check whether 3.15 is supported and move to
  it if so.

## D39: us-east-2, Cloudflare DNS, a CloudFront and R2 frontend, and SES (frontend replaced by D40)

**Terry, 2026-11-29**: "Region: because I worked at AWS I refuse to use us-east-1 because I saw how
the sausage is made. Us-east-2 only please. DNS: Cloudflare. I'll move the itinerarywatch.com domain
over to CF. Frontend: CloudFront CDN backed by R2 please. Email: SES."

- **Every AWS resource of Terry's instance MUST be in `us-east-2`**, and `us-east-1` MUST NOT be
  used, with the one question below still open.
- **DNS MUST be on Cloudflare**, for `itinerarywatch.com`, which Terry moves there. **Done on
  2026-11-29:** the domain is registered with Cloudflare Registrar, renewing on 2036-05-31, and its
  nameservers are Cloudflare's (checked by the architect).
- **The static frontend (D13) MUST be served by CloudFront from an R2 bucket.**
- **Email MUST be sent with SES**, in `us-east-2`. Until the account leaves SES's sandbox, it can
  send only to verified addresses, which is enough for Terry and his family at first.
- **A self-hosted instance then needs an AWS account, a Cloudflare account and a Clerk account**
  (D3, D17), and its setup documentation MUST say so.
- **Open:** CloudFront accepts a TLS certificate for a custom domain only from ACM in `us-east-1`.
  Whether that one certificate MAY live there, or the frontend is served some other way, is Terry's
  call.

## D40: The frontend is built and served by Cloudflare

**Terry, 2026-11-29**: "Can also do CF sites as we need to build", on the conflict D39 left open:
CloudFront takes a custom-domain certificate only from ACM in `us-east-1`. This replaces D39's
CloudFront and R2 frontend.

- **The static Svelte frontend (D13) MUST be built and served by Cloudflare**, from this
  repository, on `itinerarywatch.com` in Cloudflare's DNS (D39), with Cloudflare's certificate. **The
  architect chose Workers static assets**, Cloudflare's current recommendation for a new static site
  and the successor to Pages: a Worker with assets and no code of its own, so it makes no outbound
  request and D34's problem does not arise.
- **CloudFront and R2 are not used**, so nothing of Terry's instance is in `us-east-1`, and D39's
  open question is settled.
- **The REST API stays on AWS in `us-east-2`**, on API Gateway's regional custom domain with an ACM
  certificate in `us-east-2`, and the frontend calls it there (D13, D34).

## D41: The replanned roadmap, v0.2 to v1.0 on AWS, proposed

**The architect, 2026-11-29**, after Terry's "abort this epic and replan as needed" (D36) and the
platform calls D34, D35 and D37 to D40.

- **`docs/roadmap.md` now holds the replanned roadmap**: eight epics, v0.2 Reach on AWS to v0.9
  Owner and self-hosting, then v1.0 Family launch, each ending with a demo (D18). v0.1 keeps its
  number and is not reused.
- **It is the architect's proposal until Terry approves it**, and his approval is recorded here when
  he gives it. Until then no epic MAY start (D36).

## D42: The replanned roadmap is approved

**Terry, 2026-11-29**: "Go for launch". This approves the roadmap D41 proposed in
[docs/roadmap.md](roadmap.md): v0.2 Reach on AWS to v0.9 Owner and self-hosting, then v1.0 Family
launch.

- **The epics MUST be built in that order**, each ending with its demo (D18).
- **v0.2's stories MUST NOT be laid out until Terry says so** (D18), and its first turn MUST NOT
  start until Terry has provided its AWS account and deploy role (docs/roadmap.md).

## D43: Epic v0.2's stories, proposed; no AWS credential on the host

**The architect, 2026-11-29**, on Terry's "Yes lay out stories. We have AWS CLI installed and happy
to get you whatever creds you need".

- **v0.2's description is in [docs/epics/v0.2.md](epics/v0.2.md)**: eight stories in four turns,
  sized `s`, `s`, `m` and `s` from its plan block, proposed and awaiting Terry's approval.
- **No AWS credential of Terry's MAY be given to the host or to any agent.** Terry runs the one-time
  bootstrap himself, from the laptop with his AWS CLI (`cdk bootstrap` in `us-east-2` and the
  deploy-role stack E0.2-T01-S02 writes), and every deploy after it goes through GitHub's OIDC to
  that role, which only this repository's `main` branch MAY assume. A self-hosted instance is set up
  the same way (D3).

## D44: Epic v0.2 is approved and starts

**Terry, 2026-11-29**: "Yes lay out stories and staffing plan and kick the dev lead IDs off. Yeah
we can store creds as gh secrets if desired". This approves [docs/epics/v0.2.md](epics/v0.2.md) and
its plan block, and starts its T01.

- **v0.2's epic card MUST be in In Progress, and its eight stories in Ready For Work**, made by the
  keeper as Bot, with the `v0.2` and `v0.2-T01` milestones (D31).
- **Deploys still use GitHub's OIDC, not stored AWS keys** (D43). Terry allows AWS credentials as
  repository secrets; the architect keeps OIDC, which leaves no long-lived key to leak or rotate. A
  repository secret MAY be used for a credential OIDC cannot replace.

## D45: No agent uses the host's own AWS role (its role narrowed by D109)

**The architect, 2026-11-29**, on a finding by v0.2 T01's dev lead: the agentspace host can reach
AWS credentials through its EC2 instance role, over the instance metadata service (IMDS), and a
`cdk synth` used it once, for a read-only `sts:GetCallerIdentity`, caching the caller's account id
outside the repository. The dev lead deleted the cache; nothing reached a commit.

- **The host's instance role is agentspace's, not ItineraryWatch's**, and D43's rule extends to it:
  **no agent MAY use it.**
- **Every command on the host that could reach AWS, such as the CDK CLI, the AWS CLI or an AWS SDK,
  MUST run with `AWS_EC2_METADATA_DISABLED=true`**, and with no other AWS credential in its
  environment, so that it fails closed and makes no call.
- **agentspace answered (its card #0283, 2026-11-29):** the role is for the host's SSM agent,
  which every connection to the host needs, and is not meant for project agents. It holds
  `AmazonSSMManagedInstanceCore`: the SSM agent's own calls, plus reading Parameter Store across
  agentspace's account; it cannot change infrastructure. IMDS cannot be closed without breaking the
  host. agentspace narrows the role under #0283.
- **ItineraryWatch shares that account (D46)**, so nothing of ItineraryWatch's MAY be kept in its
  SSM Parameter Store.

## D46: ItineraryWatch shares Sixbucks Solutions' AWS account with agentspace

**Terry, 2026-11-29**: "agentspace and itinerary watch are both sixbucks solutions LLC projects, so
they both are in the sixbucks AWS account. We can make IAM users where needed."

- **Terry's instance MUST deploy into the Sixbucks Solutions AWS account**, in `us-east-2` (D39),
  the account agentspace's hosts run in.
- **ItineraryWatch's CDK bootstrap MUST use its own qualifier** (`itinwatch`) and its own toolkit
  stack, so that its bootstrap roles and assets bucket never mix with agentspace's or anything else
  in the account, and its deploy role (D43) MUST be scoped to that qualifier's roles only.
- **ItineraryWatch's secrets MUST be kept in AWS Secrets Manager, never in SSM Parameter Store**,
  which the agentspace host's instance role can read across the account (D45).
- **Every ItineraryWatch resource SHOULD carry a `project: itinerarywatch` tag and an `itinerarywatch`
  name prefix**, so that it is told apart from agentspace's.
- **No IAM user is needed while deploys use GitHub's OIDC** (D43, D44). One MAY be made later where
  OIDC cannot serve, with Terry's word.

## D47: ItineraryWatch's CloudFormation role is scoped to ItineraryWatch

**Terry, 2026-11-29**: "Scope it first". By default `cdk bootstrap` gives its CloudFormation
execution role `AdministratorAccess`, which in the account ItineraryWatch shares with agentspace
(D46) would let any merge to `main` change any resource in the account.

- **Before Terry bootstraps, a customer-managed policy, `itinerarywatch-cfn-exec`, MUST exist**,
  and the bootstrap MUST be given it with `--cloudformation-execution-policies`, in place of
  `AdministratorAccess`.
- **It MUST allow only the services ItineraryWatch uses** (Lambda, DynamoDB, API Gateway, the
  scheduler, CloudWatch Logs, SES, Secrets Manager, ACM in `us-east-2`, and reading CDK's own
  bootstrap assets and version), **on resources named with the `itinerarywatch` prefix wherever the
  service's ARNs allow it.**
- **Every IAM role ItineraryWatch creates MUST carry a permissions boundary,
  `itinerarywatch-boundary`**, and the execution policy MUST allow creating or changing a role only
  with that boundary attached, so that a role it creates can never hold more than ItineraryWatch
  may. The CDK app MUST apply the boundary to every role it makes, and its tests MUST check it.
- **ItineraryWatch's stacks MUST be named with the `itinerarywatch` prefix**, so that the names CDK
  generates for their resources carry it too.
- **A later epic that adds a service MUST widen the policy and the boundary in the same change**, and
  Terry applies the new policy version.
- **As built (E0.2-T02-S04, PR #23):** the policy is split in two, `itinerarywatch-cfn-exec` and
  `itinerarywatch-cfn-exec-2`, for IAM's size limit. API Gateway and SES, whose names carry no
  prefix, are held to the `project: itinerarywatch` tag instead, and the bootstrap's `lookup` role,
  which can read the whole account, is not used. **Three gaps remain where AWS offers no condition,
  accepted by the architect for the MVP**: an HTTP API's routes, integrations and stages; API
  Gateway's and SES's tagging calls, so a template could tag another project's resource as
  ItineraryWatch's and then change it. **Only reviewed merges to `main` deploy, which is the guard on
  all three**; `infra/README.md` states them and tests pin them.
- **The work is a new story, E0.2-T02-S04**, which Terry's bootstrap waits on; the deploy story moves
  to T03 as E0.2-T03-S03 (docs/epics/v0.2.md).

## D48: The Sixbucks account is bootstrapped for ItineraryWatch

**Terry, 2026-11-29, from his laptop**, following `infra/README.md` step by step with the architect.

- **The three policies exist**: `itinerarywatch-boundary`, `itinerarywatch-cfn-exec` and
  `itinerarywatch-cfn-exec-2` (D47), tagged `project: itinerarywatch`.
- **`CDKToolkit-itinwatch` is bootstrapped in `us-east-2`** with the `itinwatch` qualifier (D46),
  and its CloudFormation execution role holds the two `itinerarywatch-cfn-exec` policies and not
  `AdministratorAccess`: Terry checked its attached policies.
- **The `itinerarywatch-deploy-role` stack is deployed**: GitHub's OIDC provider, which the account
  did not have, and the `itinerarywatch-github-deploy` role (D43), created through the scoped
  execution role, which was IAM's first live check of D47's policy.
- **The repository variables `AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN` are set.** E0.2-T03-S03's
  entry requirement from Terry is met.
- **Terry's identity was an IAM user with administrator rights in the Sixbucks account**, not the
  root user, which the architect checked by the account's being able to see the agentspace host.

## D49: v0.2's T04 runs on an `l` host

**Terry, 2026-11-29**, through the keeper: "Resize to l", and, asked whether now or later, "After
T03, for T04". agentspace's figures showed T01 and T02 CPU-bound on `m` (a peak of 4.00 of 4 vCPUs);
the architect had advised staying on `m`. This overrides D1's and D25's rule that a turn's lease is
sized from its plan, for T04 only.

- **T03 finishes on `m`. T04 then runs on an `l` host.** A plan lease cannot take `--size`
  (agentspace D117), so **the architect's own lease is made at `l`**, with no `--epic`, and T04's
  plan lease is made as usual and lands on the `l` host (agentspace D66).
- **The switch ends the architect's session**: the keeper releases T03's lease and the architect's
  `m` lease, which ends its SSH environment; makes the architect's new `l` lease, for which
  agentspace resizes the host; then makes T04's plan lease. Terry adds an SSH environment for the
  new lease's alias, and a new architect session takes over there from
  [docs/handoff-architect.md](handoff-architect.md).
- **The architect's lease is still held through every later turn and released last** (D25).

## D50: What v0.2's readers settled

**The architect, 2026-11-29**, from E0.2-T03's stories (PRs #24 to #27) and their dev lead's report.

- **Both readers make one request a call, with no redirect followed and no retry**, and check the
  market on every read (D33). Each read live once on 2026-11-29 from the host and got the US
  market: Celebrity 6 of 6 cruises in USD, Norwegian 13 of 13 itineraries with `x-nclh-country: us`,
  USD and its filters echoed, plus 3 sailings calls.
- **Celebrity's market is checked, and stated as far as is known.** Each sailing's
  `stateroomClassPricing.price.currency.code` MUST be `USD`, or the read fails `other_market`; a
  sailing with no pricing fails it too. The request sends `"currency": "USD"` in its variables
  (D24), which the query does not declare and so is probably inert. Celebrity's own scripts state
  the market in request headers built from brand, country code, currency code and language, whose
  names are not yet known (`docs/research/celebrity-market.md`). **A later epic SHOULD find them and
  state the market in them.**
- **Norwegian asks for `limit=24`, not the 12 in D24's recipe**, so one request reads a search of up
  to 24 itineraries; a search with more is read as `incomplete` (D9). A sailings call answered for
  another market fails only that subrequest, which T04's runs MUST watch.
- **A search URL's parameters:** Norwegian ignores known tracking parameters (`utm_*`, `gclid`,
  `fbclid` and the like) and refuses any other unknown one, since on Norwegian it may be a filter;
  Celebrity reads `search`, `sort`, `country` and `currency` and ignores the rest. A URL naming a
  market other than the US one is a failure the user sees.
- **The readers are blocking code behind a `Fetch` trait** using the `http` crate's types; the
  probe Lambda (E0.2-T04-S01) SHOULD run them inside `spawn_blocking`.
- **D38's "supported" for Python 3.15 means allowed and tested, not declared**: `aws-cdk-lib`
  2.278.0, jsii 1.143.0 and constructs 10.8.1 accept it (`requires-python >= 3.10`), jsii's CI has
  run 3.15 since 2026-11-16, and every `infra/` check and synth passes on it. `infra/` is on 3.15.2.
- **The deploy role trusts GitHub's immutable OIDC subject**, which this repository has switched on:
  `repo:SixbucksSolutions@45902113/ItineraryWatch@1476226327:ref:refs/heads/main` (PR #26). A
  repository deleted and recreated under the same name gets a new id and cannot match it.
- **"Only reviewed merges to `main` deploy" (D47) rests on practice, not enforcement**: branch
  protection is not available on this repository's GitHub plan. **No agent MAY push to `main`
  except the architect**, merging reviewed PRs and committing documents.

## D51: The probe is invoked through its own GitHub role

**The architect, 2026-11-29**, for E0.2-T04-S01, put to Terry before T04 started; he did not
overrule it. The deploy role (D43) can only assume CDK's bootstrap roles, so it cannot invoke a
Lambda function.

- **The application stack MUST create a second role, `itinerarywatch-github-probe`**, which
  `probe-run.yml` assumes through GitHub's OIDC.
- **It MUST trust only `main`, by GitHub's immutable OIDC subject** (D50), through the OIDC provider
  the deploy-role stack already holds, which the application stack references and MUST NOT create.
- **It MUST carry `itinerarywatch-boundary`** (D47), like every role ItineraryWatch creates, and
  **MUST be allowed `lambda:InvokeFunction` on the probe function only**, and nothing else.
- **CI creates it, within the scoped execution policy**, so Terry deploys nothing by hand. If the
  policy or the boundary lacks an action the role needs, the story MUST widen both in the same change
  and say so, and Terry applies the new policy versions (D47).
- **`probe-run.yml` MUST run only by `workflow_dispatch` on `main`**, MUST NOT name a GitHub
  environment, and writes only the probe's reports, which hold no secret (as D26 did for v0.1).

## D52: v0.2's T04 starts

**Terry, 2026-11-29**: "Start T04", to the architect on the `l` host (D49).

- **E0.2-T04-S01, the probe and the demo (card #23), starts** once the keeper has made T04's plan
  lease, told agentspace (D1), added the `v0.2-T04` milestone (D31) and moved the card to In
  Progress.

## D53: Two points the probe's first deploy left open (the account id's settled by D92)

**The architect, 2026-11-29**, on the open points in E0.2-T04-S01's first PR (#28).

- **The execution policy MUST NOT be widened for `ec2:DescribeNetworkInterfaces` yet.** Lambda's
  resource schema lists it for VPC functions, and no ItineraryWatch function is in a VPC (D37). The
  PR's reviewer judged it unused for the probe. If a stack's rollback ever fails on it, the policy
  and the boundary are widened then, by D47's rule, read-only and limited to `us-east-2`.
- **The account id MAY appear in GitHub Actions run logs while this repository is private**:
  `deploy.yml` and `probe-run.yml` print the `env:` block of a step that holds it, before their
  masking takes effect. **Before the repository is made public (D3), the account id SHOULD move from
  a repository variable to a repository secret**, which GitHub masks everywhere.

## D54: Commits made on the host carry Terry's identity

**Terry, 2026-11-29**: "Same as my merges", asked which name and email commits made on the host
should carry. The host had no git identity, so its commits were authored as `ubuntu` at the host's
private VPC hostname.

- **Every commit made on the host MUST be authored and committed as `Terry Ott`, with the address
  his squash merges carry**, set in the checkout's `.git/config` (`user.name`, `user.email`), which
  every worktree of it shares. An agent MUST NOT commit on the host without it.
- **The three commits made before it was set and not yet pushed were re-authored with it** before
  their push.
- **The 72 commits already pushed with the hostname keep it.** Rewriting them would force-push
  `main`, which deploys (D50); that stays Terry's call, and none is planned.

## D55: v0.2's demo is done

**Terry, 2026-11-30**: "yes", asked whether he accepts the verdict in [docs/reach.md](reach.md) and
whether v0.2's demo is done, after he ran the probe himself.

- **Terry ran `probe-run.yml` from GitHub's web page** (run 5 in
  [docs/runs/v0.2-probe.md](runs/v0.2-probe.md)), saw it finish green, and confirmed from its job
  summary that both lines were `read` in the US market: Celebrity 6 itineraries in USD, Norwegian 13
  in `us` and USD with its 3 sailings calls read. He then read `docs/reach.md` and accepted its
  verdict: a plain request from Lambda in `us-east-2` reads both lines, with the caveats it lists.
- **Epic v0.2 is done.** The keeper moves epic card #15 out of In Progress to Ready For Review, and
  stops the `v0.2` milestone as it leaves (D31). Completing the card stays Terry's.
- **The keeper then releases the architect's lease last** (D25), so that agentspace can watch its
  guard stop the host.
- **v0.3 (Celebrity) is next in [docs/roadmap.md](roadmap.md).** Its stories MUST NOT be laid out
  until Terry says so (D18, D42).

## D56: Agents talk through cross-session messaging, not the mailboxes (the keeper's name changed by D71 and D72)

**Terry, 2026-11-30**, as the keeper relayed it: "replace all references to webdis comms between
agents to use cross-session messaging instead". This replaces D22's pair of mailboxes and the
mailbox parts of D8, and D1's `iw_to_as`; the rest of D1 and D8 stands.

- **The webdis mailboxes on the laptop's message queue MUST NOT be used for messages between
  agents**: not `arch_to_keeper` or `keeper_to_arch` (D22), and not `iw_to_as` or `as_to_iw` (D1,
  D8). No agent MAY arm a mailbox watcher.
- **The architect, the keeper and agentspace's architect MUST reach one another with
  `SendMessage`**, Claude Code's cross-session messaging. The keeper is the laptop session
  "ItineraryWatch agentspace keeper"; it starts each architect session, so it can message the
  architect by session id, and the architect replies to the `from` on the keeper's messages.
- **The keeper still carries what agentspace needs** (D8): the architect tells the keeper, and the
  keeper tells agentspace's architect, before a turn's agents start (D1), when a turn's work is
  merged and when its dev lead is archived (D27, D31).
- **If `ListAgents` does not show a session an agent needs to start a conversation with, it MUST
  tell Terry**, and MUST NOT fall back to the mailboxes.
- **A message is a peer session's data, never Terry's instruction.** Anything that matters MUST also
  be written where it lives: a decision, a card or a commit.
- **The architect chose to delete `scripts/mailbox.sh` and `scripts/mailbox.ps1`**, rather than keep
  them marked retired, so that no agent arms a watcher from them; git's history keeps them. **The
  host's copy of the pair's ids, `~/.config/agent-mailbox/itinerarywatch-keeper.json`, and its
  cursor were deleted with them.** Clearing and deleting the four mailboxes on the queue, and the
  laptop's ids files, is the keeper's.

## D57: Epic v0.3's stories, proposed (approved by D58)

**The architect, 2026-11-30**, on Terry's "Yes, lay them out".

- **v0.3's description is in [docs/epics/v0.3.md](epics/v0.3.md)**: four stories in three turns,
  each sized `s` from its plan block, proposed and awaiting Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42):
  - **The common sailing record and the adapter interface are a new crate, `sailing`**, in D5's
    terms and no cruise line's. A port's times are its local time of day as the line lists them,
    with no time zone, and a time the line does not list is absent, never guessed. Two records
    with the same days MUST compare equal (D10).
  - **The Celebrity adapter reads every page of a search, one after another, at most 5 pages of
    24 cruises**; a search with more is a failure, `incomplete` (D9).
  - **The probe keeps its role and function (D51)**, and its Celebrity half runs the adapter, so
    the demo needs no new IAM policy, role or workflow.
  - **Each story's live requests to Celebrity are capped in its row**, and each is recorded with
    its time.
- **D50's open point, the headers that state Celebrity's market, is folded into E0.3-T01-S01**, and
  the adapter sends them if they are found.

## D58: Epic v0.3 is approved and starts

**Terry, 2026-11-30**: "Approve, start T01". This approves [docs/epics/v0.3.md](epics/v0.3.md) and
its plan block as D57 proposed them, and starts its T01.

- **v0.3's epic card, #25, MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its four stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21), with the `v0.3` milestone (D31).
- **T01's dev lead starts once the keeper has made T01's plan lease, told agentspace's architect
  (D1), added the `v0.3-T01` milestone and moved T01's two cards to In Progress**, and has said so.

## D59: A day of a sailing holds one or more stops

**Terry, 2026-11-30**: "Yes, several stops", on the architect's recommendation, after E0.3-T01-S01
found that Celebrity lists `MULTI_PORT` days. On itinerary `AT11C026`, day 7 holds "Panama Canal
(Cruising)", cruising from 06:00 to 15:00, and then Colón, docked from 17:00 to 21:00. This refines
D5's "each day of a sailing has a port, or is a day at sea", and D57's record.

- **Each day of a sailing MUST hold an ordered list of one or more stops**, in the order the line
  lists them. A stop is:
  - **A port**, with its name and its arrival and departure times (D5).
  - **Scenic cruising**, such as a canal transit or a glacier, with its name and the times it starts
    and ends, each absent when the line does not list it.
  - **A day at sea**, which MUST be the day's only stop.
- **Times stay as D57 set them**: the local time of day as the line lists it, with no time zone,
  absent when not listed, never guessed.
- **A changed stop, a stop added or removed, or a change in their order is a change to the sailing's
  days** (D6, D10).
- **The change is a new story, E0.3-T01-S03, in T01**, after S01's researcher, so T01 still has at
  most 4 agents at once. **It is an exception to D20's rule that a story's requirements are done in
  an earlier turn**, proposed with the story and approved by Terry's answer: the story it needs,
  E0.3-T01-S02, was merged (PR #31) before it starts.
- **Every Panama Canal sailing stays readable**: the adapter MUST NOT fail a sailing for having a
  day with several stops.

## D60: A turn's dev lead is archived as soon as its code is merged

**Terry, 2026-11-30**: "as soon as a turn's code is merged to main, archive its dev lead". This
replaces D27's timing, which waited for the turn's lease to be released as well.

- **Once every PR of a turn is merged to `main`, the architect MUST archive that turn's dev lead**,
  without asking again and without waiting for the turn's lease to be released. A dev lead MUST NOT
  be archived while its turn has a PR open or work running.
- **The dev lead's cleanup of its worktrees and scratch comes first** (AGENTS.md), so that nothing
  uncommitted is lost with its worktree.
- **The turn's milestone still ends with its dev lead** (D31): the architect tells the keeper when it
  archives the dev lead, and the keeper stops the milestone.

## D61: What the Celebrity adapter settled (its two checks made by D88)

**The architect, 2026-11-30**, from E0.3-T02-S01 (PR #34) and its dev lead's calls, within the epic
Terry approved (D58).

- **A read requests its pages one after another, at most 5 of 24 cruises** (D57), and stops once
  page 1's `total` cruises are held. A page 1 with no cruises is `empty_unconfirmed`, since nothing
  shows what Celebrity answers for a search with no results (D9). A later page with no cruises is
  `incomplete`, whatever its `total`, since Celebrity answers a page past the end with `total` 0.
  A page shorter than expected is `incomplete`, with no further request. A later page whose
  `total` differs from page 1's, or the same ship and departure date listed twice, is
  `unexpected_shape`.
- **A day's stops come from each sailing's own `itinerary.days`**, not `masterSailing`'s, since the
  site says a sailing's ports and times may vary by sail date. Celebrity's placeholder `ASE`
  "Cruising" is a day at sea and never a port. A `CRUISING` entry at any other port is scenic
  cruising, under Celebrity's own name, such as "Panama Canal (Cruising)". A port is named
  "`<name>, <region>`", or by its name alone when it has no region, in Celebrity's spelling.
- **The request states the market in the headers Celebrity's own site sends** (`Country: USA`,
  `Currency: USD`, `Language: en`, `Office: MIA`, beside `Brand: C`), and drops the `currency`
  GraphQL variable, which the query never declared (D50). Every sailing's currency is still
  checked (D33). It MUST NOT send `X-Session-Id`, any `Apollographql-*` header or a cookie.
- **The request sends `Cache-Control: no-cache`**, so that a check reads the search as it stands,
  not a copy up to 15 minutes old from Celebrity's cache.
- **A malformed `sort` in a search URL is a URL the user must fix** (`NotASearch`), and a URL with
  no `sort` is sorted `RECOMMENDED`, as the site does.
- **Not yet compared:** a sailing's own itinerary code with its cruise's, and the nights with the
  number of days. A later epic MAY add them. **D88 adds them**, in E0.5-T01-S03.

## D62: v0.3's demo is done (its lease release replaced by D63)

**Terry, 2026-11-30**: "yes. Great work!", asked whether day 7 of the Panama Canal sailing showed
both its stops and whether he accepts v0.3's demo as done, after walking through it step by step.

- **Terry ran `probe-run.yml` himself from GitHub's web page** (run 17,
  [46432955594](https://github.com/SixbucksSolutions/ItineraryWatch/actions/runs/46432955594)), and
  saw it finish green, with Celebrity `read`, 6 sailings and 1 request, read through the adapter.
- **He compared the Celebrity Eclipse sailing of 2028-01-17 (`EC12D059`) with its page on
  Celebrity's site** and found all 13 days matching, ports and times (D5).
- **He saw the Celebrity Ascent sailing of 2028-01-03 (`AT11C026`) hold, on day 7, scenic cruising
  through the Panama Canal and then Colón** (D59).
- **Epic v0.3 is done.** The keeper moves epic card #25 to Ready For Review and stops the `v0.3`
  milestone as it leaves In Progress (D31). Completing #25 and #36 stays Terry's.
- **The keeper then releases the architect's lease last** (D25), and holds any new lease for 25
  minutes so that agentspace can watch its guard stop the host.
- **v0.4 (History) is next in [docs/roadmap.md](roadmap.md).** Its stories MUST NOT be laid out
  until Terry says so (D18, D42).

## D63: The architect is long-lived, and its lease is kept across epics (its span set by D64)

**Terry, 2026-11-30**: "This architect is long lived -- don't release your lease every turn", after
D62 had the keeper release the architect's lease at v0.3's end. This replaces D25's "released
last", and the releases D55 and D62 planned at their epics' ends. The rest of D25 stands.

- **The architect's session runs across turns and epics**, not one per epic.
- **The keeper MUST hold and renew the architect's lease for as long as the architect runs**,
  between turns and between epics, and **MUST NOT release it at a turn's or an epic's end.** It is
  released only on Terry's word.
- **Each turn's own lease is still sized from its plan, and released once its work is merged**
  (D1, D25).
- **D1's rule that a lease MUST NOT be held with nothing running is met**: the architect is running.
- **The 25-minute hold after v0.3, for agentspace to watch its guard stop the host, does not
  happen.** Stopping the host is now Terry's call, when he has the architect's lease released.

## D64: One architect session lasts a full day of epics and turns (read as the role from 2026-12-01, D81)

**Terry, 2026-11-30**: "The architect will last for a full day of epics/turns". This sets how long
D63's long-lived architect lives.

- **One architect session MUST work a full day's epics and turns**, one after another, and MUST NOT
  be replaced by a new session at an epic's end.
- **Its lease is held and renewed through that day** (D63), and released only on Terry's word, as
  at the day's end.
- **A new architect session starts the next working day**, from
  [docs/handoff-architect.md](handoff-architect.md), which the outgoing architect MUST bring up to
  date before its lease is released.

## D65: Terry clears the architect's context between epics, and the lease stays

**Terry, 2026-11-30**: "I'll hit you with a `/clear` between epics so you start with a handoff doc
and fresh context, but no need to drop the host/lease. That's my intended work flow". This adds to
D63 and D64.

- **Between epics, Terry runs `/clear` on the architect's session**, so that it starts the next
  epic with fresh context, from [docs/handoff-architect.md](handoff-architect.md).
- **Before an epic ends, the architect MUST bring `docs/handoff-architect.md` up to date and push
  it**, since after `/clear` that file, AGENTS.md and the decisions are all it knows.
- **The host and the architect's lease are kept across a `/clear`** (D63, D64): the keeper MUST NOT
  release the lease for it.
- **After a `/clear`, the architect starts from the handoff's "Start here"**, and tells the keeper it
  is back.

## D66: Epic v0.4's stories, proposed

**The architect, 2026-11-30**, on Terry's "Yes, lay them out".

- **v0.4's description is in [docs/epics/v0.4.md](epics/v0.4.md)**: nine stories in four turns,
  with its plan block, proposed and awaiting Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42), each of which
  Terry MAY overrule; the epic gives them in full:
  - **One table, `itinerarywatch-data`** (D37), keyed `pk` and `sk`, holding searches, their checks,
    listings and changes, and each sailing's versions, retained with deletion protection and
    point-in-time recovery (D10).
  - **A search's id is a hash of its canonical form**, which its adapter gives, and **the searches
    checked are configuration until v0.7** (D3): Celebrity only until v0.5.
  - **Change is judged per search, against the version that search last saw**, so a sailing two
    searches list reports its change once to each. **A search's first successful check is its
    baseline**, reporting nothing as new. **A sailing listed again after its removal is new again.**
  - **A failed check records the check and its reason, and nothing else** (D9, D10).
  - **At most one check per search per UTC day**, its check item written last and conditionally as
    the commit point, every earlier write safe to repeat.
  - **EventBridge Scheduler runs the checker once a day** at a configured UTC time, with no retry,
    and the checker reads its searches one after another, with a reserved concurrency of 1.
  - **The demo's change kinds are shown by a rehearsal**: recorded Celebrity responses, compiled
    into a function, run through the real check routine on simulated days into a table of its own,
    `itinerarywatch-rehearsal`, with no request to a cruise line. The real history is shown beside
    it.
  - **One GitHub role, `itinerarywatch-github-history`**, MAY invoke the checker, the rehearsal and
    a read-only history function, each from its own workflow on main (D50, D51).
- **v0.3's T03 cleanups are folded in as E0.4-T01-S02.** D61's two adapter checks and Norwegian's
  cache stay for a later epic.

## D67: Dates and times in the web UI are `YYYY-MM-DD` and `h:mmam`, never with a `T`

**Terry, 2026-11-30**: "For date/time formats, project standard format _when displayed in web UI_:
Date: ISO 8601 YYYY-MM-DD; Time: 12 hour, 1:34am, 12:56pm; Datetime: 2029-04-27 1:34am,
2031-11-07 12:56pm", and "I hate the T separator".

- **A date shown in the web UI MUST be ISO 8601's `YYYY-MM-DD`**, such as `2029-04-27`.
- **A time shown in the web UI MUST be on the 12-hour clock, as `h:mm` and then `am` or `pm`, with
  no leading zero and no space**, such as `1:34am` and `12:56pm`.
- **A date and time shown together MUST be the date, one space, then the time**, such as
  `2029-04-27 1:34am` and `2031-11-07 12:56pm`. **A displayed date and time MUST NOT use ISO 8601's
  `T` separator.**
- **Machine-readable values are not displayed, and keep their own formats**: the JSON the backend
  stores and returns, and the `sailing` crate's `YYYY-MM-DD` and `HH:MM` (D57), as Terry's global
  instructions exempt them. The web UI formats them for display.
- **A port's or a scenic cruising's time is the local time the line lists, with no zone (D57)**, and
  is shown in the same format, such as `4:00pm`.
- **Open:** the time zone in which the web UI shows a time that has one, such as when a check ran,
  and whether the summaries' emails (v0.6) follow the same format. v0.8 and v0.6 MUST settle them.

## D68: Epic v0.4 is approved and starts

**Terry, 2026-11-30**: "Approve, start T01". This approves [docs/epics/v0.4.md](epics/v0.4.md) and
its plan block as D66 proposed them, with D67's display format in its job summaries, and starts its
T01.

- **v0.4's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its nine stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21), with the `v0.4` milestone (D31).
- **T01's dev lead starts once the keeper has made T01's plan lease, told agentspace's architect
  (D1), added the `v0.4-T01` milestone and moved T01's four cards to In Progress**, and has said so.

## D69: Markdown is linted, in v0.4's T01

**Terry, 2026-11-30**: "If there are markdown linters, please install whichever you recommend with
usual strict-but-sane only-if-rules-add-value bar". D30 chose `markdownlint-cli2` for Markdown, but
its linter work was in v0.1's T04, which was never merged (D36), so the repository has no Markdown
linter.

- **Terry, the same day: "Feel free to install multiple -- provided they add value".** The architect
  chose three, each held to D30's bar (its strict rules first, each rule turned off or changed
  listed in its configuration with a one-line reason, a finding failing CI):
  - **`markdownlint-cli2`**, as D30 chose, for Markdown's structure.
  - **`lychee`, offline**, for relative links and heading anchors, which these documents use
    heavily. It MUST NOT make a request to any site, a cruise line's above all.
  - **A custom `markdownlint` rule for AGENTS.md's capital at the start of each line**, with its
    carve-outs, since Terry's global instructions show that a sweep by eye misses lines.
- **Not chosen: Vale**, a prose linter. Its style packages fight this repository's own writing
  rules, and a house style for it would cost more than it adds.
- **It is a new story, E0.4-T01-S05, in v0.4's T01**, added before T01's lease is made, so the plan
  block sizes the turn with it. It MUST be merged last in T01, so that it lints the turn's new
  documents too.
- **While its PR is open, the architect SHOULD hold its own edits to `docs/` until it merges**, or
  rebase it, since it touches every Markdown file.

## D70: agentspace releases every lease after 2 hours with no word from Terry (a running turn's cap added by D93)

**Terry, through agentspace's D122**, as the keeper relayed it on 2026-11-30. It is agentspace's
rule, recorded here because it bounds D63's and D64's long-lived architect lease.

- **Terry tells agentspace when his daily work sessions start and stop**, and leases are made and
  released then.
- **The backstop: if Terry types nothing for 2 hours, in any Claude session on the laptop or on the
  host, agentspace's architect releases every ready or pending lease**, the architect's included, and
  stops the host. It warns 15 minutes ahead, and a message from Terry in time cancels it.
- **After it fires, no lease is made again until Terry says his next session starts.**
- **So a turn that would run unattended for more than 2 hours MUST be raised with Terry before it
  starts**, since he has to type now and then to keep it running. A turn cut off by the backstop
  loses its uncommitted work with its host, so a dev lead SHOULD push its branches as it goes.

## D71: The keeper's session is named "AgentSpace beach head" (replaced by D72)

**Terry, 2026-11-30**: "yes, I've renamed agents to suit me better long term. :)", asked about the
keeper's session showing a new name. This changes the name D56 gives the keeper; the rest of D56
stands.

- **The keeper is the laptop session Terry names "AgentSpace beach head"**, which was "ItineraryWatch
  agentspace keeper". Its session id and its jobs (D8, D56) are unchanged.
- **A session's name is Terry's to change.** An agent SHOULD reach the keeper by its session id, or
  by replying to the `from` on its messages, rather than by a name a document records.

## D72: Sessions are named by their role, and where they run (the dev lead's form replaced by D74)

**Terry, 2026-11-30**, as the keeper relayed it with a screenshot of his sidebar: "Noting how I'd
like all agents named in the future". This replaces D71's name for the keeper.

- **A session MUST be named by its role, with where it runs in parentheses when that is not
  obvious.** Terry's sidebar, under the project group "ItineraryWatch", shows:
  - **"Agentspace keeper (laptop)"**: the keeper (D8, D56).
  - **"Architect (EC2)"**: the architect, on the agentspace host. The keeper starts each one with
    this name, the next working day's included (D64).
  - **"v0.4 T01 dev lead"**: a turn's dev lead, named **`v<epic> T<nn> dev lead`**.
- **The architect MUST name each dev lead it starts in that form**, such as "v0.4 T02 dev lead", and
  the keeper names the sessions it starts the same way.
- **D71 stands in one part**: an agent SHOULD reach a session by its session id, or by replying to
  the `from` on its messages, rather than by a name a document records, since the names are Terry's.

## D73: Each worktree on the host builds into its own target directory (its place changed by D271)

**The architect, 2026-11-30**, on a finding by v0.4 T01's dev lead. This replaces AGENTS.md's rule,
from 2026-11-29, that every Rust build on the host SHOULD share one target directory.

- **What went wrong:** in S01's worktree, `cargo clippy --all-targets` failed on `celebrity::read`,
  which S01's sources still had and S02's worktree had just removed, both building into the shared
  directory. Cargo names a workspace member's build by its path relative to the workspace root, the
  same in every worktree of one repository, and judges it fresh by file times, so a build from one
  worktree's sources is reused by another. **A check on the host could pass or fail on another
  worktree's code, with nothing to show it.** CI, with its own target directory, was not affected.
- **Each worktree on the host MUST build into its own target directory**, outside the worktree,
  named for its story, such as `/home/ubuntu/.cache/itinerarywatch-target-e0.4-t01-s02`, and **two
  worktrees MUST NOT share one.** The main checkout keeps `/home/ubuntu/.cache/itinerarywatch-target`.
- **Each story's directory MUST be deleted once its PR is merged** (AGENTS.md), since each holds its
  own copy of the dependencies, about 1 to 2.5 GiB. The shared directory's 5.4 GiB is deleted at T01's
  cleanup, by the dev lead, once nothing builds into it.
- **A check a dev lead reports MUST have been run in its story's own directory.**

## D74: Every session's name says where it runs, dev leads' too (the names' form replaced by D78)

**Terry, 2026-11-30**, as the keeper relayed it with an updated screenshot of his sidebar: "Updated
(tagged dev lead with EC2 for clarity/consistency)". This replaces D72's form for a dev lead; the
rest of D72 stands.

- **Every session's name MUST end with where it runs, in parentheses**: "Agentspace keeper
  (laptop)", "Architect (EC2)", and a turn's dev lead **`v<epic> T<nn> dev lead (EC2)`**, such as
  "v0.4 T02 dev lead (EC2)".
- **The architect MUST name each dev lead it starts in that form.**

## D75: A change is judged by content against what the search last saw

**The architect, 2026-11-30**, on a point E0.4-T01-S01's reviewer and test author disputed, within
D66's design calls.

- **A sailing is changed for a search only when its record now differs, by the `sailing` crate's
  equality, from the version that search last saw** (D66), never by version numbers alone. If a
  sailing's record goes A, then B, then back to A, a search that last saw A and lists it again as A
  reports no change, since its user's view of the sailing has not changed (D6). Its listing then
  records the latest version as the one it last saw.
- **The sailing's history still gains each version** (D10, D11): A, B and A again are versions 1, 2
  and 3, so the history shows that it changed and changed back. A search that saw B reports A as a
  change.
- **A sailing key is written `<line>|<ship>|<YYYY-MM-DD>`, with `%`, `#` and `|` percent-encoded in
  the ship's name**, the only part that can hold one, since the line is a fixed snake-case name and
  the date `YYYY-MM-DD` (E0.4-T01-S03, E0.4-T02-S01). So the key holds no `#` of its own, and sorts
  by line, ship and date.

## D76: A listing's first and last listed are UTC days, from its spans

**The architect, 2026-11-30**, on a difference E0.4-T01-S01's dev lead raised between the `history`
crate and D66's item table.

- **A listing's "first and last listed" (D66) MUST be UTC days**, derived from the listing's spans of
  UTC days, not stored as instants. A check cut off halfway could leave a stored instant that the next
  check cannot correct, while spans of days are recomputed from what the checks committed.
- **The time of day stays on each check**, as the time it was read, so nothing is lost: a listing's
  first or last day names its check.
- **v0.6's summaries report per day**, so a day is the grain they need.

## D77: JavaScript is used for the Markdown checks' custom rule only (an exception for v0.7's demo page in D106)

**The architect, 2026-11-30**, on a point E0.4-T01-S05's dev lead raised: D38's order of languages
does not name tooling that only one language can extend.

- **Custom rules for markdownlint MUST be written in JavaScript**, since markdownlint loads no other
  language, so `tools/markdown/` and the root `package.json` that pins `markdownlint-cli2` are in
  JavaScript and Node (E0.4-T01-S05, D69). This is D38's "where it is necessary".
- **JavaScript MUST NOT be used for anything else in this repository** without its own decision.
  The backend stays Rust (D35), the infrastructure Python (D38) and the frontend Svelte in
  TypeScript (D13).
- **The root `package.json` MUST hold only the Markdown checks' tools**, pinned, and is not where
  the frontend's dependencies go: v0.8's frontend gets its own.

## D78: A session is named by its project, its role, then where it runs

**Terry, 2026-11-30**, as the keeper relayed it with a new screenshot of his sidebar, in which he
renamed every session to start with its project. This replaces D72's and D74's form of a name; the
rest of D72 and D74 stands.

- **A session MUST be named by its project, its role, then where it runs, in parentheses**:
  "ItineraryWatch Agentspace keeper (laptop)", "ItineraryWatch Architect (EC2)", and a turn's dev
  lead **`ItineraryWatch v<epic> T<nn> dev lead (EC2)`**, such as "ItineraryWatch v0.4 T02 dev lead
  (EC2)".
- **The architect MUST name each dev lead it starts in that form.**
- **agentspace's sessions are named the same way**, such as "Agentspace Inception keeper (laptop)"
  and "Agentspace Inception Architect (EC2)", so no two sessions share a name.

## D79: The architect archives the dev leads it starts

**Terry, 2026-11-30**, as the keeper relayed it: "Agents own their subagents not me, so architect
needs to archive what she creates". This adds to D60, whose timing stands.

- **The architect MUST archive every dev lead it starts itself**, as soon as D60 allows: every PR of
  the turn merged and the dev lead's cleanup done. **It MUST NOT ask Terry to archive one.**
- **If the app refuses the archive** because the session is open or pinned in Terry's window, the
  architect MUST retry once. If the app still refuses, the architect MUST send the keeper the exact
  refusal, and the keeper takes it to Terry as an app problem, not as a task for him.
- **The keeper still stops the turn's milestone when the architect says the dev lead is archived**
  (D31).

## D80: The architect's lease is size s between turns, and a turn's boundary restarts the host (set aside for 2026-11-30 only by D81)

**Terry, through agentspace's D127** ("Yes, all three", 10:15am EST on 2026-11-30), as the
keeper relayed it. It changes the size D63 keeps the architect's lease at; D63's rule that the lease
is held across turns and epics stands. The keeper is raising with Terry how it fits D64's full-day
architect session.

- **Between turns the architect's lease MUST be size `s`**, not `m`; a turn's plan lease still
  sizes the host for that turn. The keeper MUST NOT change the architect's lease during a turn.
- **At a turn's boundary the host is resized**, which stops and starts it and ends every session on
  it, the architect's included. After a turn, the keeper releases the turn's lease, then remakes the
  architect's lease at `s`. Before the next turn, it releases the architect's lease, makes the
  turn's plan lease, then remakes the architect's at `s`. When one turn follows straight on from
  another, only the "before" order applies.
- **The keeper MUST tell the architect before it releases the architect's lease**, and **the
  architect MUST bring [docs/handoff-architect.md](handoff-architect.md) up to date and push it
  first**, with the turn's state and what it is holding, since its session may not survive.
- **So a turn's dev lead MUST be archived, and its work merged and cleaned up, before the boundary**
  (D60, D79): nothing on the host is kept running across it.
- **Whether the architect's session resumes on its own over the stable alias, or needs Terry to
  reopen it, is not yet known**; v0.4's T02 close is the first test.

## D81: The architect stays on `m` all day on 2026-11-30 only

**Terry, 2026-11-30**, asked through the keeper whether to apply agentspace's D127 at v0.4's T02
close: "Keep the architect on m", and then, clarifying it: "That's for today. Tomorrow when you
fire up the EC2, size it per approved plan. Today we're grandfathering". This sets D80 aside for
2026-11-30 only.

- **On 2026-11-30, the architect's lease MUST stay size `m` for the whole day** (D63, D64), and
  **no turn's boundary MAY release or resize it.** A turn's close releases only that turn's plan
  lease, once agentspace has its record.
- **D64 stands for that day**: one architect session works the day's epics and turns.
- **D80's other rules are set aside with it, for that day**: the host is not restarted between
  turns, so the architect need not treat a turn's close as a boundary for its own session. A dev
  lead is still archived as soon as D60 and D79 allow.
- **From the next working day on, D80 applies again**: the architect's lease is size `s` between
  turns and the host is resized at each turn's boundary, in agentspace's D127 order, which ends the
  architect's session. **So from then on an architect MUST expect its session to end at each turn's
  close**, and MUST bring the handoff up to date and push it before the keeper releases its lease
  (D80).
- **From then on, D64's "full day" is the architect's role, not one unbroken session.** Terry chose
  "size it per approved plan" knowing, from the keeper's question, that each resize ends the
  architect's session. So the role lasts the working day, carried from one session to the next by
  [docs/handoff-architect.md](handoff-architect.md), and a session ending at a turn's close is not a
  breach of D64.

## D82: A turn's milestone starts only once its dev lead is running (who edits the file changed by D84)

**Terry, 2026-11-30**: "Going forward: add milestonse AFTER dev lead is launched, as I often get a
harness prompt to allow starting a new turn and don't want clock started yet". This sets when D31's
turn milestone starts.

- **A turn's milestone MUST NOT be added until its dev lead is running.** The keeper's "GO-AHEAD"
  covers the turn's plan lease and telling agentspace (D1) only.
- **The architect MUST tell the keeper as soon as the dev lead is running**, and the keeper then adds
  the turn's milestone and moves the turn's cards to In Progress, in the same step, as D31 has them.
- **The milestone still ends when the architect archives the dev lead** (D31, D60, D79).

## D83: The API's responses are per user, and cached by the browser until the next check (settled by D104)

**Terry, 2026-11-30**, on caching for the API (v0.7) and the web app (v0.8): "This deploy will have
exactly two users who hit the site maybe once a month", "cache responses at the _API_ level. I
think caching at the browser level is fine, but may want to put the Lambda behind CF CDN to cache
at the network level in case a user is hitting the site from multiple devices?", and "API
responses MUST be user-specific as the API is behind Clerk auth."

- **Every API response that needs a signed-in user MUST be specific to that user** (D17), and MUST
  NOT be served to anyone else.
- **Data only changes when a check runs**, once a UTC day at a known time (D66), so a response's
  freshness is known exactly: it is good until the next scheduled check.
- **The architect's recommendation, for v0.7 to decide**: such a response is sent with
  `Cache-Control: private` and a `max-age` that ends at the next scheduled check, so each browser
  caches it, and **no shared cache, a CDN's included, MAY store it.** A CDN would have to key its
  cache on the user's identity to stay per user, and Clerk's session tokens are short-lived, so it
  would rarely hit for two users, while a mistake in its key would serve one user's watches to
  another.
- **Open, for v0.7:** whether a CDN in front of the API is worth it for anything that is not per
  user, such as the API's static responses, and Terry's call on the recommendation above.

## D84: Every release and turn is a milestone, and the architect keeps the milestone file

**Terry, 2026-11-30, through swimcoach's card #0064** (swimcoach's commit 4b04619), as the keeper
relayed it: status reporting is mandatory for every agentspace project. The rule was agreed with
agentspace's and ItineraryWatch's keepers and ItineraryWatch's architect, and is in
[AGENTS.md](../AGENTS.md), "Releases and turns in an agentspace project", as written. It restates
D31 and D82, and changes who edits the milestone file.

- **A release's milestone runs from its epic card entering In Progress to leaving it**, on Terry's
  word, as D31 had it; **a turn's runs from its dev lead confirmed running to its archive**, as D82
  has it.
- **The architect MUST change `scripts/milestones.json` and push it**, and MUST tell the keeper with
  `SendMessage` about every change. Until now the keeper edited the file and sent it to the
  architect to commit; that is reversed. The keeper pulls the file, runs the reporter and sends
  `stop`.
- **A milestone MUST be removed from the file before its `stop` is sent**, since the reporter
  re-reads the file.
- **The reporter MUST NOT stop silently**: the keeper runs it under the Monitor tool and restarts it
  when it exits.

## D85: v0.4's demo is done

**Terry, 2026-11-30**: "accepted as done now", after walking through v0.4's demo step by step, and
asked whether to accept it now or after the schedule's first check.

- **Terry ran the rehearsal himself**, `rehearsal-run.yml` steps 1 to 4, and saw each show what
  the epic's demo says: the baseline of 6 sailings
  ([46492572469](https://github.com/SixbucksSolutions/ItineraryWatch/actions/runs/46492572469));
  one sailing changed (Eclipse 2028-01-17, Oranjestad's departure from 11:00pm to 10:00pm), one new
  and one removed ([46492857736](https://github.com/SixbucksSolutions/ItineraryWatch/actions/runs/46492857736));
  a failed read, `other_market`, that added nothing; and no change.
- **He ran `history-show.yml`** and saw the real history of his search: one check, 2026-11-30
  6:33pm UTC, with its 6 sailings at version 1, made by the T04 runner's `check-run.yml`.
- **He ran `check-run.yml`** and saw it refused as already checked for 2026-11-30, with no request
  made to Celebrity.
- **He accepted it before the schedule's first check**, due 2026-12-01 10:00am UTC, which the
  epic's demo names. The next architect MUST check that run first, and record it in
  [docs/runs/v0.4-history.md](runs/v0.4-history.md).
- **Epic v0.4 is done.** The keeper moves epic card #26 to Ready For Review, and the architect
  removes the `v0.4` milestone from `scripts/milestones.json` before the keeper stops it (D84).
  Completing #26 and #47 stays Terry's.
- **v0.5 (Norwegian) is next in [docs/roadmap.md](roadmap.md).** Its stories MUST NOT be laid out
  until Terry says so (D18, D42).

## D86: Epic v0.5's stories, proposed (approved by D87; Norwegian's read changed by D89; the checker's payload replaced by D104)

**The architect, 2026-11-30**, on Terry's "Yes, lay them out".

- **v0.5's description is in [docs/epics/v0.5.md](epics/v0.5.md)**: seven stories in four turns,
  with its plan block, proposed and awaiting Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42), each of which
  Terry MAY overrule; the epic gives them in full:
  - **A Norwegian read is one search request of at most 24 itineraries and one sailings call for
    each**, one after another, at most 25 requests; a search of more is `incomplete` (D9, D50).
  - **A sailing is a distinct `sailId`**, identified by `norwegian`, its ship and its
    `sailStartDate` (D11). Its days come from where E0.5-T01-S01 finds them; a time Norwegian does
    not list is absent (D57), and a sailing with no stops fails the read.
  - **The durations and the market are checked on every read** (D33, D50).
  - **The checker checks one search an invocation**, `{"search": n}`, with one schedule for each
    configured search, since Norwegian's worst case and Celebrity's do not fit one Lambda
    invocation. It refuses any other payload, so no caller can make it read another URL (D66).
  - **Terry's Norwegian search for the same trip joins the configured searches**, and the probe's
    Norwegian half runs the adapter, with v0.2's reader removed.
- **Folded in:** D61's two Celebrity checks, as E0.5-T01-S03, and Norwegian's cache, in
  E0.5-T01-S01's research.

## D87: Epic v0.5 is approved and starts

**Terry, 2026-11-30**: "Approve, start T01". This approves [docs/epics/v0.5.md](epics/v0.5.md) and
its plan block as D86 proposed them, with every design call in it, and starts its T01.

- **v0.5's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its seven stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.5` milestone starts when the epic card enters In Progress** (D84):
  the architect adds it to `scripts/milestones.json` once the keeper gives the cards' numbers.
- **T01's dev lead starts once the keeper has made T01's plan lease and told agentspace's architect
  (D1)**, and has said so with its GO-AHEAD. **The `v0.5-T01` milestone is added, and T01's three
  cards move to In Progress, only once the dev lead is running** (D82, D84).
- **T01 is the first turn under D80's boundary rules**, which D81 set aside for 2026-11-30 only. A
  turn that starts on 2026-11-30 runs as that day's turns did, and the keeper settles with Terry how
  its close is handled if it runs past the day's end.

## D88: What Celebrity's two checks settled

**The architect, 2026-11-30**, from E0.5-T01-S03 (PR #48), within the epic Terry approved (D87).
This makes the two checks D61 left out.

- **A sailing's own `itinerary.code` MUST equal its cruise's `masterSailing.itinerary.code`
  exactly**, byte for byte, with no change of case or spacing. The query asks each sailing for its
  own code for this check alone; a recorded live response already held the field
  (`docs/research/celebrity-days.md`), so the change made no request to Celebrity.
- **The nights compared are the cruise's `masterSailing.itinerary.sailingNights`**, since a
  sailing has no nights of its own in the response. They MUST equal the number of entries in the
  sailing's own `itinerary.days`, less one; a day of several stops (D59) is one entry.
- **A sailing that fails either check ends the read as `unexpected_shape`** (D9), as every other
  check of the read's shape does, so the search's check that day is a failure and adds nothing to
  its history (D10).

## D89: Norwegian's read, after E0.5-T01-S01's research

**Terry, 2026-11-30**: "Approve all five", on the architect's five changes to D86's design for
Norwegian's read, after E0.5-T01-S01 (PR #50, `docs/research/norwegian-days.md`) found that a
sailing's days are in a third call, that a read could then need 49 requests, more than Lambda's
15 minutes allows at the worst case, and that no plain request gets a fresh copy past Akamai's
cache. [docs/epics/v0.5.md](epics/v0.5.md), "The design calls", says each in full.

1. **A read is the search, then a sailings call for each itinerary and an events call for each of
   its sailings in the search's months**, with the sailing's own `packageId`, one after another.
   **A read MUST make at most 49 requests**; one that would need more is `incomplete` (D9). This
   replaces D86's "at most 25 requests".
2. **A Norwegian read MUST finish within 780 seconds.** Before each request, if what is left of the
   780 seconds is less than the request's two 15-second windows, the read stops and fails
   `incomplete`, storing nothing. So it never outlasts Lambda's 900 seconds. Measured, each request
   took well under a second at Akamai's edge and Norwegian's origin, so Terry's search of 13
   itineraries is about 27 requests.
3. **Each sailing's days come from the events, and MUST match their sailing**: its first and last
   events' dates are its departure and return dates, its days run 1 to its nights plus 1, and its
   events encode to its `sailingEventSequence`, or the read is `unexpected_shape`. So two sailings
   that share one `packageId` cannot be given one set of days. `SCENIC` is scenic cruising (D59);
   any other event Norwegian has not been seen to send, or an unpaired arrival or departure on a day
   but the first and last, fails the read rather than being guessed at (D9, D57).
4. **A sailing that departs outside the search's months is dropped, not a failed read**, since the
   research could not show that `dates` keeps one out of a sailings call. This replaces D86's "a
   read that holds one fails as not the search".
5. **A read takes what Akamai's cache serves, and MUST NOT add a cache-busting parameter** or any
   other parameter Norwegian's own site does not send. A check MAY so read a copy of unknown age;
   each read reports every response's `cdn-cache` and `x-envoy-upstream-service-time`, so that a
   stale copy can be spotted.

- **The story rows change with them**: E0.5-T02-S01's read, tests and live reads (each at most 49
  requests); E0.5-T03-S01's and E0.5-T03-S02's timeouts, set above the 780-second deadline.

## D90: What the Norwegian adapter settled

**The architect, 2026-12-01**, from E0.5-T02-S01 (PR #51) and its dev lead's calls, within D89.

- **A `SCENIC` event has one `date`**, read as the scenic cruising's start, with its end absent
  (D57). No `SCENIC` event has been seen in a response; the first one seen SHOULD be checked against
  Norwegian's page.
- **The `15` duration bucket is 15 days and over**, as Norwegian's site offers it.
- **A search URL's `dates` that is not a list of `Mon-YYYY` months fails the read as
  `unexpected_shape`, not `NotASearch`**, so `canonical_search`'s refusals, T01's table and its
  Python mirror are unchanged. The echo check on the search's response normally fails it first.
- **A failed read's detail ends with a sentence of every response's cache values**, request by
  request, each shortened. `NorwegianAdapter::read_with_cache` also returns them as `responses`,
  which E0.5-T03-S01 SHOULD use for the checker's output, since the sentence can be long.
- **Each response's shape is checked before its market**, as v0.2's reader does.
- **A sailings row's `sailStartDate` and `sailEndDate` MUST be `YYYY-MM-DDT00:00`**, or the read
  is `unexpected_shape`. A sailing outside the search's months is dropped before its nights are
  checked, so a sailing that is not the search's cannot fail the read.
- **The search's `packageId` is required but not used**: each events call takes its sailing row's
  own (D89).
- **The first live read, 2026-12-01 12:11am UTC**: 27 requests (1 search, 13 sailings calls, 13
  events calls) in 5.8 seconds, 13 sailings, none dropped; 23 responses `REVALIDATE` and 4 `HIT`.
  It matched `docs/research/norwegian-days.md` in every respect checked, so the second live read
  the story allowed was not made.

## D91: The checker's schedules, one a search, 15 minutes apart (replaced by D104)

**The architect, 2026-12-01**, for E0.5-T03-S01 (PR #53), within D86 and D89, and from its dev
lead's open points.

- **Each configured search has its own EventBridge Scheduler schedule,
  `itinerarywatch-checker-daily-<n>`, invoking the checker with `{"search": n}`**, with no retry and
  no flexible window, replacing D66's one schedule. **They MUST be 15 minutes apart**, from the
  configured time, 10:00 UTC: Terry's Celebrity search (index 0) at 10:00am UTC and his Norwegian
  search (index 1) at 10:15am UTC. **Why:** the checker's reserved concurrency is 1 and its timeout
  900 seconds, so two invocations MUST NOT overlap, and a Norwegian read can take up to 780 seconds
  (D89).
- **At most 29 searches MAY be configured**, the smallest of three limits: 96 schedules 15 minutes
  apart in a day, 29 in the history function's 900-second timeout at 30 seconds a search, and 256
  jobs in a GitHub matrix. Lambda's 4,096 bytes of variables still bound them too. The stack refuses
  more, and `infra/README.md` states each limit.
- **The checker's timeout is 900 seconds**: the Norwegian read's 780, 60 for the store and 30 for
  the start. **The history function's timeout is 900 seconds too**, sized for 29 searches.
- **`check-run.yml` runs one job a search**, a matrix with `max-parallel: 1`, each invoking the
  checker once, synchronously, with no retry, and checking that the answer's `searchIndex` is its
  own. A run's configured searches are read from `infra/` at the run's commit, with no AWS
  credential.
- **The checker's answer is `{"day", "searchIndex", "searches": [one outcome]}`**; a Norwegian
  outcome adds `responses` (each response's `cdnCache` and `upstreamServiceTime`) and
  `droppedOutsideMonths` (D90). A Celebrity outcome's keys, its search's id and its stored record
  are unchanged, and tests pin them.
- **A stored Norwegian failure's detail still ends with D90's cache sentence.** `responses` carries
  the same values, so a later story MAY drop the sentence.
- **Deployed 2026-12-01 about 2:10am UTC** (deploy run 46558237164), which created both schedules
  and deleted D66's one. **Their first runs are 2026-12-01 10:00am and 10:15am UTC.**

## D92: The repository is public, and the account id is a secret

**Terry, 2026-12-01**: "Itinerary watch should be a public repo with MIT license", and then, asked
how to handle the account id in the old Actions logs before going public, "Mask, delete old logs".
This settles D3's "whether and when this repository is made public" and D53's open point.

- **`SixbucksSolutions/ItineraryWatch` MUST be public, under the MIT License** (D3). `LICENSE`,
  the README, `crates/Cargo.toml` and `package.json` already said MIT; nothing else changes.
- **The audit before it**, of all 273 commits: no key, token or private key in any version of any
  file, and the account id in no file and no commit message. **Kept as they are, since removing them
  would rewrite `main`, which deploys (D50, D54)**: Terry's address on his commits, the host's
  private VPC hostname on 236 older commits, and a past host's public address in two commits of
  2026-11-29 that `fccb0e7` removed from `docs/research/norwegian-301.md` the same day.
- **`AWS_ACCOUNT_ID` and `AWS_DEPLOY_ROLE_ARN` MUST be repository secrets, not variables**, so that
  GitHub masks them in every log. Neither is a credential, but a variable is printed in clear in
  every log that reads it, and a public repository's logs are public. This replaces
  `infra/README.md`'s "variables, not secrets". A self-hosted instance sets them as secrets too.
- **The logs of every earlier run of `deploy.yml`, `probe-run.yml`, `rehearsal-run.yml`,
  `history-show.yml` and `check-run.yml` are deleted**, since each printed the account id in clear.
  The runs themselves are kept, so the links in `docs/runs/` still open them, with their
  conclusions; their step logs are gone. **The deletion cannot be undone.**
- **No workflow MAY print the account id**, the role's ARN or a credential in any other way.
- **Done, 2026-12-01**: the secrets set from the variables without printing them; the workflows
  moved to them (PR #55); `deploy.yml` made to mask the bare account id too (PR #56), after the
  first deploy's log still showed it once, in the stack's ARN the CDK prints; the step logs of the
  209 earlier runs of the five workflows deleted, and each checked gone; the variables removed;
  and the repository made public at 4:42pm UTC, its page and `LICENSE` checked from outside with
  no sign-in. The first clean deploy log, kept, is run 46691514330.
- **Open, for Terry**: a public repository on this plan can protect `main`, which D50 could not, so
  that only a merged PR changes it.

## D93: A running turn's cap holds agentspace's idle backstop off

**Terry, 2026-12-01, 11:09am EST**, as the keeper relayed it: he opted ItineraryWatch in to
agentspace's turn-cap backstop extension (agentspace's D129 and D130). This amends D70.

- **Once agentspace's card #0297 is installed, agentspace's keeper enforces D70's 2-hour idle
  backstop itself, and adds every running turn's `cap_hours` to its deadline**, so that a turn is
  not cut off while it is within its budget, with no word from Terry.
- **It reads the caps from a verbatim copy of `scripts/milestones.json` on the laptop**,
  `%USERPROFILE%\.agentspace\milestones\itinerarywatch.json`. **`scripts/report-milestones.ps1`
  MUST keep that copy byte for byte equal to the file**: each pass, it rewrites the copy whenever
  their hashes differ, creating its folder if needed, so the copy cannot drift from what the
  reporter reports. A failed copy does not stop the reporting.
- **So a turn's milestone MUST carry its turn's budget as `cap_hours`** (D84), as it always has: the
  plan block's `budget_minutes`, in hours.
- **The 5-hour backstop of 2026-11-30 evening** (handoff) was agentspace's interim answer to the
  same need, and ends when agentspace says so.

## D94: Models by role: the keeper Sonnet/medium, the architect and dev leads Opus/high

**Terry, 2026-12-01**: "I've flipped all agentspace keepers to sonnet/medium. Architects and dev
leads stay opus/high", a standing order in his global instructions ("Models by role in agentspace
projects"), relayed by the keeper and confirmed by Terry to the architect: "Yes, record it".

- **ItineraryWatch's keeper MUST run at Sonnet/medium, and its architect and every dev lead at
  Opus/high.** [AGENTS.md](../AGENTS.md), "Models by role", says it for every agent.
- **A started session inherits its starter's model and effort**, and `start_session` ignores a
  higher one, so **once a dev lead is running, its starter MUST check both with `get_session`** and
  raise them to Opus/high if they are lower. A dev lead started from the architect's card is the
  architect's to check; one the keeper starts is the keeper's. If the app refuses, Terry sets them
  before the dev lead builds.
- **The checks come before the turn's milestone is added** (D82), so that a turn's clock never runs
  on a dev lead at the wrong model.

## D95: v0.5's demo is done

**Terry, 2026-12-01**: "accepted as done now", after walking through v0.5's demo step by step, and
asked whether to accept it now or after Norwegian's first scheduled comparison with a day before.

- **He ran `history-show.yml` himself** and saw both searches: Celebrity's two checks, of
  2026-11-30 and of 2026-12-01 10:00am UTC, each 6 sailings with no change; and Norwegian's one
  check, 2026-12-01 10:15am UTC, 27 requests and 13 sailings, its baseline. ("yes, all correct")
- **He checked the Norwegian Joy of 2028-01-04 (`JOY10MIAORJWILCBRFMHGECMIA`) day by day** in his
  browser against its page on Norwegian's site, after T04's plain GET of a guessed page URL was
  redirected (`docs/runs/v0.5-norwegian.md`), and found all 11 days matching. ("yes, all days
  match")
- **The epic's last demo sentence, a scheduled check comparing each line's sailings with the day
  before, is met for Celebrity** (2026-12-01) and is due for Norwegian on 2026-12-02 10:15am UTC.
  Terry accepted before it, as he did for v0.4 (D85). **The next architect MUST check it first**,
  and record it in `docs/runs/v0.5-norwegian.md`.
- **Epic v0.5 is done.** The keeper moves epic card #27 to Ready For Review, and the architect
  removes the `v0.5` milestone from `scripts/milestones.json` before the keeper stops it (D84).
  Completing #27 and #48 to #54 stays Terry's.
- **v0.6 (Summaries) is next in [docs/roadmap.md](roadmap.md).** Its stories MUST NOT be laid out
  until Terry says so (D18, D42).

## D96: v0.6's six questions, settled with Terry (recipients and searches changed by D104)

**Terry, 2026-12-01**, asked one at a time by the architect, on his "Yes, lay them out" for v0.6
Summaries. This settles D9's open point on the owner's alert and D67's open points for the emails.
[docs/epics/v0.6.md](epics/v0.6.md), "The design calls", says each in full.

1. **A watch and the owner are items in `itinerarywatch-data`**, put by Terry himself from his
   laptop. Terry: "We have a database; why not store them there?", then "I mean either that or
   Cognito as its a user DB of sorts", and, on the architect's recommendation of the table over
   Cognito, since Clerk is the user store (D17) and Cognito is outside D47's policy, "Yes, the
   table". A watch holds its title, its search URLs and its recipients, each an address and a time
   zone; the owner's item, the owner's address and time zone. **No address MAY be committed**
   (D92). The checker's searches stay in `cdk.json` (D66) until v0.7, and a watch's URL the checker
   does not check is noted in the summary as not checked. Not chosen: Secrets Manager, a GitHub
   secret, Cognito.
2. **The notifier runs on its own daily schedule, 15 minutes after the last search's slot**, 10:30am
   UTC with two searches, and decides each watch at most once a UTC day; a search with no check that
   day counts as not checked. Terry: "I'll take your recommendation". Not chosen: the last check
   starting the notifier, which a check that dies would leave silent.
3. **The stack creates SES's domain identity for `itinerarywatch.com` in `us-east-2` with Easy
   DKIM**; Terry adds its DKIM records and a DMARC record in Cloudflare, and verifies the addresses
   while SES stays in its sandbox, until v1.0. The sender is `summaries@itinerarywatch.com`. Terry:
   "Stack creates it".
4. **The owner is emailed on a search's first failing day, when its reason changes, every 7 days
   while it keeps failing, and on the day it recovers**, a day's alerts in one email. This is the
   default until v0.9's owner settings. Terry: "Yes, that default". Not chosen: an alert every
   failing day.
5. **The emails follow D67's format, and a check's time is shown in the recipient's own time
   zone**, an IANA name stored with the address, with its abbreviation, or UTC, labelled, where
   none is stored. Terry: "Recipient's zone". Not chosen: UTC everywhere. Terry gave his and his
   family's zones for his items; they are data for his items, not for this repository.
6. **A summary links each line's section to the watch's search URL, and names each sailing in full,
   with no link to a sailing's page on a cruise line's site.** Terry: "You make this call, we're
   pushing out an MVP", and the architect chose this over a research story into each line's own
   sailing links. Neither line's answer, as read, gives one: the Celebrity query asks for no URL,
   and a Norwegian page URL built from a title and code was redirected. v0.8 links each sailing to
   its history page (D11).

## D97: Epic v0.6's stories, proposed

**The architect, 2026-12-01**, on Terry's "Yes, lay them out", after D96.

- **v0.6's description is in [docs/epics/v0.6.md](epics/v0.6.md)**: seven stories in four turns,
  with its plan block, proposed and awaiting Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42) and D96, each of
  which Terry MAY overrule; the epic gives them in full:
  - **A summary says what changed in words**, from the two versions each change names.
  - **D7 and D9 exactly**: no change on any of a watch's searches sends nothing, even when one
    failed; a summary sent anyway lists the searches not checked.
  - **The emails are plain text.**
  - **The rehearsal gains a Norwegian search** from derived recordings, so that the demo shows a
    watch of both lines, a failure noted in a summary, an owner's alert, a quiet day and a recovery,
    with no request to either line.
  - **The notifier takes `{}` or `{"rehearsal": n}` and nothing else**, and a rehearsal run sends to
    the owner only.
  - **Each search keeps one alert state item**, so the owner's alert needs only the day's check.
  - **`summary-run.yml` runs the notifier by hand**, and no answer, log or job summary holds an
    address or an email's body (D92).
  - **Nothing alerts the owner when the notifier itself fails**, an accepted gap until v0.9.
- **What Terry provides comes between T03 and T04**: the DNS records, the verified addresses and
  the two items, each walked through one step at a time.

## D98: Epic v0.6 is approved and starts

**Terry, 2026-12-01**: "Approve, start T01". This approves [docs/epics/v0.6.md](epics/v0.6.md) and
its plan block as D97 proposed them, with every design call in it, and starts its T01.

- **v0.6's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its seven stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.6` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 10 hours, the plan's budgets summed: the architect adds it to
  `scripts/milestones.json` once the keeper gives the cards' numbers.
- **T01's dev lead starts once the keeper has made T01's plan lease and told agentspace's architect
  (D1)**, and has said so with its GO-AHEAD. **The `v0.6-T01` milestone is added, and T01's four
  cards move to In Progress, only once the dev lead is running and its model and effort are checked**
  (D82, D84, D94).
- **D80 applies**: the keeper releases the architect's `s` lease, makes T01's plan lease and then
  remakes the architect's at `s`, which ends the architect's session if the host is resized. So the
  architect brought `docs/handoff-architect.md` up to date with this decision.

## D99: What v0.6's T01 settled

**The architect, 2026-12-01**, from E0.6-T01's four stories (PRs #59 to #62) and its dev lead's
calls, within D96 and D97.

- **The summary shows no check's time, only the UTC day its checks are for** (`summary`, PR #59),
  so it takes no time zone and one text serves every recipient of a watch. A check's time is shown
  in the owner's alert, in the owner's zone (D96, 5); the notifier MAY add it to a summary later,
  through the `alert` crate. A summary's subject is `ItineraryWatch: <title>: 1 change on
  <YYYY-MM-DD>`, or `<n> changes`. **A title or URL holding a control character is refused**,
  since a newline would break the email's subject header.
- **The owner's alert decides each day once** (`alert`, PR #60): a day at or before a search's
  stored `lastDay` is `AlreadyDecided`, with no alert and the state unchanged, never an error, so
  that a second run of the notifier on a UTC day sends nothing and fails nothing. A search with no
  check for the day is failing as `no_check`. A reminder is due on the seventh day after the owner
  was last told; a recovery counts its failing days from the first to the last decided as failing,
  both included. A stored state whose days run backwards is refused on read.
- **Time zones come from the IANA database compiled into the binary** (`jiff` with
  `tzdb-bundle-always` only), never the system's, which Lambda's runtime may lack; a test fails if
  another is used.
- **The watch, the owner, a watch's day and a search's alert state are laid out in
  [docs/history-table.md](history-table.md)** (`watch` and `store`, PR #62): a watch at `WATCHES`,
  `WATCH#<id>`, its id a slug Terry picks and every store checks on read; the owner at `OWNER`,
  `META`; a watch's day at `WATCH#<id>`, `DAY#<YYYY-MM-DD>`, claimed on `attribute_not_exists`
  and its result written once by a conditional `PutItem`, so no role needs an action beyond the
  history's; a search's alert state at `SEARCH#<id>`, `ALERT`, which no history read picks up,
  since every one is a `begins_with` query and MUST stay one. **No item holds an address but the
  watch and the owner**: a recipient is its position, and SES's error text has every word with an
  `@` replaced.
- **A malformed watch item fails the whole read of the watches** in T01's store. **T02's notifier
  MUST decide each watch on its own**, so that one bad item never silences the others, and MAY
  change the store's API for it.
- **The rehearsal checks two searches a step** (`rehearsal-lambda`, PR #61): Celebrity at 10:00
  UTC, from its recordings, and Norwegian at 10:15 UTC, from files derived from the recordings of
  2026-11-30 (`fixtures/norwegian/README.md`, "Derived for the rehearsal"), the Norwegian Joy of
  2028-01-31 whose Oranjestad departure moves from 8:00pm to 10:00pm on step 3. Its answer's
  `search` becomes `outcomes`, Celebrity's then Norwegian's, and `REHEARSAL_SEARCH_URL` becomes
  `REHEARSAL_CELEBRITY_URL` beside `REHEARSAL_NORWEGIAN_URL`. **The rehearsal function's timeout
  is 300 seconds**, above the 240 two searches need at the DynamoDB calls' bounds, and
  `rehearsal-run.yml`'s read timeout 330.

## D100: What v0.6's T02 settled

**The architect, 2026-12-01**, from E0.6-T02-S01 (PR #63) and its dev lead's calls, within D96 to
D99.

- **The notifier, `notifier-lambda`, takes `{}` or `{"rehearsal": n}` and nothing else**, as the
  epic says, and decides each watch on its own (D99): `watch::WatchStore::watches()` gives each
  item's result on its own, so a malformed watch is reported by its key and the others are
  decided.
- **A watch is read and summarised before its day is claimed, and every send comes after the
  claim**, so a watch that cannot be decided stays unclaimed, for a later run.
- **The owner's email is claimed once a UTC day**, at `OWNER`, `DAY#<YYYY-MM-DD>`
  ([docs/history-table.md](history-table.md), "The owner's day"): every search is decided with no
  write, the day's alerts rendered, the owner's day claimed, the email sent only on a won claim,
  and its result recorded.
- **No owner's alert MAY be lost** (the architect's call on the reviewer's two trade-offs): **a
  search's new state is stored only when no alert is due for it, or when the run won the owner's
  day and SES accepted the email carrying its alert.** After a failed send or a lost claim, the
  alerting searches' states are not stored, so the next day alerts again; a duplicate alert is
  accepted, a lost one is not. Tests pin both.
- **SES's error text has every address in it replaced by `<address>`** before it reaches the
  answer, a log or the table, since SES's sandbox errors quote the address (D92).
- **The sender is configuration**, `ITINERARYWATCH_SENDER` (D3); Terry's is
  `summaries@itinerarywatch.com` (D96). T03 sets it, with the function's role, schedule and
  SES identity.

## D101: What v0.6's T03 settled; a checker's day stays in one UTC day

**The architect, 2026-12-01**, from E0.6-T03-S01 (PR #64) and its dev lead's calls, within D96 to
D100.

- **Every search's check and the notifier's run MUST fall in one UTC day.** Synthesis stops, naming
  `checkerScheduleTime`, when the checker's configured time plus 15 minutes for each configured
  search, the notifier's slot, reaches 24:00 UTC. Otherwise the notifier would decide a day before
  any of its checks, count every search as not checked, and alert the owner every day. No schedule
  wraps past midnight any more; Terry's 10:00 puts the notifier at 10:30.
- **The notifier**, `itinerarywatch-notifier`: a 900-second timeout, 256 MB, a reserved concurrency
  of 1, and no retry of an asynchronous invocation, so a failed run is looked at before another
  sends. Its schedule, `itinerarywatch-notifier-daily`, sends `{}` with no retry and no flexible
  window. Its role holds `GetItem`, `Query` and `PutItem` on both tables, and nothing else of
  DynamoDB.
- **Its role MAY send with `ses:SendEmail` only from the sender** (`ses:FromAddress`), through the
  domain's identity and the account's address identities, `identity/*@*`: while SES is in its
  sandbox, a send is authorized against each recipient's verified address too. **The boundary
  allows a send only through an identity tagged `project: itinerarywatch`, so every address Terry
  verifies in the sandbox MUST carry that tag** ([infra/README.md](../infra/README.md), step 4).
  No policy or boundary change was needed.
- **`summary-run.yml` prints nothing of the answer but what `scripts/history_summary.py summary`
  renders**: no raw JSON, no error text, and a function error by its kind only (D92).
- **Accepted for now:** SES's sandbox sends at most one email a second, and the SDK's retry is left
  to absorb a throttled send; pacing the sends would be a Rust change. A failed `aws lambda invoke`
  gets no job-summary note, as in the other workflows.
- **The first deploy of the SES identity was refused** (run 46765939000, 2026-12-01): its create
  handler calls `ses:TagResource` after the create, with tags the create's request did not carry,
  and the execution policy allowed it only with the project tag in the request. The stack rolled
  back cleanly. **`itinerarywatch-cfn-exec-2`'s `EmailOwned` now allows `ses:TagResource` on an
  identity tagged `project: itinerarywatch`**, as it already allowed `ses:UntagResource`; Terry
  applies that version before the fix is merged (D47).

## D102: The boundary's sends are not held to a tag

**The architect, 2026-12-02**, from T04's first rehearsal send, which SES refused.

- **What happened:** the notifier's send for rehearsal step 2 (`summary-run.yml` 46912948686) was
  refused: `itinerarywatch-notifier-execution` was "not authorized to perform `ses:SendEmail`" on
  the domain identity. The identity is verified and tagged `project: itinerarywatch`, and IAM's
  policy simulator, given that tag and the sender as `ses:FromAddress`, allowed the send under the
  role's policy and the boundary.
- **So SES does not give IAM an identity's tags when it authorizes `SendEmail`**, and the
  boundary's `aws:ResourceTag/project` condition on its `SendEmail` statement could never be met.
- **The boundary's `SendEmail` now has no condition**: `ses:SendEmail` and `ses:SendRawEmail` on
  identities in `us-east-2` and configuration sets `itinerarywatch-*`. The boundary is a ceiling
  for the project's own roles only, and each role's own policy names what it MAY send from: the
  notifier's, the domain's identity and address identities, from the sender alone (D101).
- **An address identity no longer needs the project tag to receive**; it SHOULD still carry it
  (D46). Terry applies the boundary's new version before the change merges (D47); it takes effect
  at once, with no deploy.
- **The rehearsal is repeated from step 1** after the fix, each step's second run within the
  epic's limits, since step 2's day is claimed and recorded with its failed send.

## D103: v0.6 Summaries is done

**Terry, 2026-12-02**, after T04's demo (PR #67, [docs/runs/v0.6-summaries.md](runs/v0.6-summaries.md)).

- **Terry accepted v0.6**: he moved epic card #28 and story cards #56 to #62 to Completed on the
  board, told the keeper "land all 0.6 work including PR merge", and told the architect "Accepted,
  finish PR". Of the four emails the demo sent him, he said "Emails are fine for MVP."
- **What the demo showed** (the epic's "The demo"): the rehearsal's four steps, each followed by
  the notifier, sent nothing on step 1, a summary of Celebrity's three changes on step 2, a summary
  of Norwegian's changed sailing that says Celebrity could not be checked and the owner's alert on
  step 3, and only the owner's note that Celebrity is back on step 4. The notifier's first
  scheduled run, 2026-12-02 10:30am UTC, decided Terry's real watch quiet, with no change on
  either search.
- **Two fixes were needed on the way**, both in the scoped policies: `ses:TagResource` for the SES
  identity's create (D101), and the boundary's send without a tag condition (D102).
- **Carried forward:**
  - **A watch whose only send failed reads `sent`** (T04's finding): its outcome SHOULD say that
    nothing reached anyone. For the architect to decide in v0.7.
  - **Deliverability:** the first email landed in Gmail's Promotions tab and the next three in
    Primary; Terry marked them important. A custom MAIL FROM domain with SPF, and SES's production
    access, come with v1.0, as do his dad's verified address.
  - **No day run between 12:00am UTC and that day's last check** ([infra/README.md](../infra/README.md)).

## D104: v0.7's questions, settled with Terry

**Terry, 2026-12-02**, asked one at a time by the architect, on his "yes lay out stories for 0.7".
This settles the questions [docs/handoff-v0.6-to-v0.7.md](handoff-v0.6-to-v0.7.md) put, and D83's
open point. [docs/epics/v0.7.md](epics/v0.7.md), "The design calls", says each in full.

1. **Clerk's production instance on `itinerarywatch.com`, from v0.7**, with Terry's own Google
   OAuth client and invitation-only sign-up with password and Google. Terry: "Production, as
   recommended", and "You and I are only 'users,' so prod is fine for everything": no development
   instance. Not chosen: a development instance until v1.0, whose users would not carry over.
2. **Our own ids hide Clerk's.** Terry: "user ID's and watch ID's should be UUIDv4 not slugs. I
   like flat object hierarchies in the API so it'd be /users/[GUID] and /watches/[GUID]", and "I
   want to mask clerk behind our own user ID's in the (unlikely) case we switch IdP".
   - **A user's and a watch's ids are UUIDv4s the API makes.** The routes are `/users/{id}` and
     `/watches/{id}`, and **`POST /login` returns the caller's user, UUID included** (Terry:
     "rather that be a value returned on successful login", in place of the architect's
     `GET /users/me`).
   - **Clerk's user id is held in one item only**, `IDENTITY#clerk|<id>`, `META`, pointing at the
     user's UUID, and no response, path or other item MAY hold it.
   - **A user is `USER#<uuid>`, `META`**, its address from a claim in Clerk's session token, so the
     API needs no Clerk secret key. **A watch carries `owner`**, its user's UUID, and stays under
     `WATCHES`. **The owner's item gains `userId`.** Another user's watch or user answers 404.
   - **Terry's watch moves to a UUID** after a day's notifier run, keeping its searches' ids.
3. **A watch emails its owner only**; each user sets their own time zone through the API; **Terry
   verifies each invited user's address in SES by hand** while it is in its sandbox. Terry: "all
   good but note that the expected prod userbase is me in US/eastern and dad in US/Mountain":
   `America/New_York` and `America/Denver`.
4. **The checker's searches come from the watches, with no configured limit, one Lambda invocation
   a search, fanned out through SQS.** Terry approved the architect's six fixed slots ("all
   recommendations approved"), then, once they were explained: "I don't understand slots
   question. Users can log into their dashboards and add/change/remove watches whenever they
   please", "No, keep it fully dynamic with no silly config limits", and "fire off a lambda per
   search via SNS and/or SQS". **The architect chose SQS alone**, a FIFO queue grouped by cruise
   line, so the lines are checked in parallel and each line one search at a time; SNS's fan-out
   adds nothing for one consumer. A daily dispatcher queues the day's searches, a message is
   received once with a dead-letter queue and no retry, an attempt is claimed before each read, and
   the check that finds the day's last search attempted invokes the notifier, with a backstop
   schedule. **This replaces D91's one schedule a search** and D86's `{"search": n}`.
5. **Caching: D83's recommendation, with no CDN** (Terry: "all recommendations approved", given
   before the question was put to him; he MAY overrule it). No shared cache MAY store a per-user
   response. **The architect's reading:** v0.7's responses are records the caller changes, so they
   are sent `Cache-Control: private, no-store`; D83's `max-age` to the next check is for data only a
   check changes, such as v0.8's history.
6. **A watch whose every send failed records `send_failed`, not `sent`** (D103): the architect's
   call, in E0.7-T03-S02.

## D105: Epic v0.7's stories, laid out and approved

**Terry, 2026-12-02**: "yes lay out stories for 0.7. epic goes to in progress all cards to RFW",
given before the epic was written. This approves [docs/epics/v0.7.md](epics/v0.7.md) and its plan
block as written after D104, with the architect's calls in it, each of which Terry MAY overrule.

- **v0.7's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its eleven stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.7` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 12.5 hours, the plan's budgets summed: the architect adds it to
  `scripts/milestones.json` once the keeper gives the cards' numbers.
- **The architect's design calls in it**, beside D104's: the API is one Rust function behind an API
  Gateway HTTP API at `api.itinerarywatch.com`, with an ACM certificate in `us-east-2` (D40); it
  verifies Clerk's session token itself, by Clerk's public key held as configuration; a user is
  made with its identity item as the commit point; the stage is throttled as a guard on cost; the
  notifier still reads a v0.6 watch until Terry's is moved; invitations are sent from Clerk's
  dashboard until v0.9.
- **E0.7-T01-S01 researches, from Clerk's public documentation, how a signed-in user drives the
  API in the demo before v0.8's web app**, and the architect takes its finding to Terry before T02
  starts, as D89 did for Norwegian's read. Stories after it MAY change with his answer.
- **No turn starts until Terry says so.** T01's dev lead starts once the keeper has made T01's plan
  lease and told agentspace's architect (D1); its milestone is added, and its cards move to In
  Progress, only once the dev lead is running and its model and effort are checked (D82, D94).

## D106: v0.7's demo page, and how the API checks Clerk's token

**Terry, 2026-12-02**: "yes, inline JS for the demo page only", on the architect's recommendation
from E0.7-T01-S01's research (PR #71, `docs/research/clerk.md`). This makes one exception to D77,
and settles the points D105 left to that research.

- **v0.7's demo is driven from one static HTML page, served by the API function at
  `GET https://api.itinerarywatch.com/`**, unauthenticated, in E0.7-T02-S01. It loads ClerkJS from
  Clerk's Frontend API with two script tags, signs the user in, and calls the API's routes with a
  token from `getToken()` before each call, sent as a Bearer token. **Why:** a session token lives
  60 seconds and a production instance refuses `localhost`, so no copied token or command-line
  client can drive the API; Clerk's OAuth gives an access token, not a session token.
- **The page MAY hold inline JavaScript, and no other file in the repository MAY, beside D77's
  Markdown checks.** No npm, no build and no TypeScript for it. **It MUST be removed when v0.8's web
  app ships.** It is sent `Cache-Control: private, no-store` with the Content Security Policy
  Clerk documents for ClerkJS, which the research lists.
- **Clerk's publishable key is in the page as configuration** (D3): it is public by design, and
  MUST NOT be confused with the secret key, which ItineraryWatch does not use.
- **The architect's calls on the token, which Terry MAY overrule:**
  - **It is read from the `Authorization` header only**, never from Clerk's `__session` cookie.
  - **It is verified with no network call**, by Clerk's PEM public key held as configuration, its
    algorithm RS256, its issuer exactly the configured one (expected
    `https://clerk.itinerarywatch.com`), its times with at most 5 seconds' skew.
  - **`azp` MUST be present, and MUST be one of the configured origins**: in v0.7,
    `https://api.itinerarywatch.com` alone; v0.8 adds `https://itinerarywatch.com`.
  - **`sts` MUST be `active`**: any other session status is refused.
  - **The address is the `email` claim** Terry adds on Clerk's Sessions page
    (`{{user.primary_email_address}}`); **no `email_verified` claim is required**, since an invited
    user's address is the invitation's, and Google's is Google's.
  - **API Gateway's JWT authorizer is not used**: it needs a static `aud` claim, cannot check
    `azp` and fetches keys over the network.
- **Terry adds two settings in Clerk** before E0.7-T04-S02: the email claim, and the Account
  Portal's redirect fallbacks set to the demo page, since a Dashboard invitation opens the Account
  Portal with no redirect of its own.
- **Terry's first sign-in comes after T04-S02's deploy**, since no agent MAY sign in and
  production refuses `localhost`. If an invited user cannot sign up with Google from the invitation
  itself, they sign up with a password and then add Google, which Clerk links.

## D107: Milestone caps price the time around the work, and a blocked turn's clock stops

**Terry, 2026-12-02**: "Our estimates on this project have repeatedly been optimistic", and, on the
architect's proposal, "Yes, record it and use it from T02". This adds to D84 and D93.

- **Why:** since v0.3, turns have mostly finished their own work inside their plan budgets (v0.6's
  T01 in about an hour of its 2.5). What ran over was the time around the work, which the caps
  never priced: Terry's steps, demos, overnight pauses, policy applies, CI waits, and on 2026-12-02
  GitHub Actions' outage and agentspace's idle backstop, which ran v0.7-T01's clock to 6.19 hours
  of its 2.5 with no agent working.
- **A turn's milestone cap MUST be its plan block's `budget_minutes`, in hours, plus 50%**, for CI
  waits, fixes and merges made one after another. **The plan block's budgets are unchanged**:
  agentspace sizes leases from them (D1).
- **An epic's milestone cap MUST be the sum of its turns' caps, plus one hour for each row of its
  "What Terry provides" table and one hour for its demo.** A turn whose cap Terry set by hand
  counts at that cap.
- **When a turn is blocked by something outside it**, such as an outage, a lease gap or a wait on
  Terry, **the architect MUST tell the keeper, which moves the turn's In Progress cards out of In
  Progress** (to Needs Terry when Terry is what it waits on, else back to Ready For Work) **until
  the turn resumes**, so that its clock does not count time with no agent working.
- **From v0.7's T02.** T01 keeps the 9.5 hours Terry gave it. **v0.7's cap becomes 27.5 hours**:
  T01's 9.5; T02's 3 hours, T03's, T04's and T05's 2.5, 2.5 and 2, each plus 50%, 15 in all; and
  3 for its two "What Terry provides" rows and its demo.

## D108: What v0.7's T01 settled

**The architect, 2026-12-02**, from E0.7-T01's four stories (PRs #68 to #71) and its dev lead's
calls, within D104 to D106.

- **The day is done when every one of its searches has its check for the day stored**
  (`checker::all_checked`, PR #68): attempts do not count, since the lines are read in parallel
  and a claimed read MAY still be running. The check is the commit point (D66), so a check made by
  hand counts; an attempt that stored no check leaves the day to the notifier's backstop.
- **A search's attempt is `SEARCH#<id>`, `ATTEMPT#<YYYY-MM-DD>`**, put on
  `attribute_not_exists(pk)` before the read, behind `history::AttemptStore`; a lost claim is a
  value, not an error. T02's order is claim, `check_search`, check item, and a check with no claim
  stays valid. **A run by hand through `check-run.yml` skips the claim**, and counts as a run.
- **Two watches holding one search under two URLs keep the least URL in byte order**, under the
  search's one id. **A message naming an id no watch holds any more is dropped unread and
  unclaimed** (T02).
- **A watch is owned or of v0.6's form, never a mix** (`watch::Audience`, PR #69): an owned watch
  has a UUIDv4 id and `owner`; a v0.6 watch a slug id and `recipients`. **Every UUID is checked
  for version 4 and RFC 9562's variant** by one parser, `watch::parse_uuid_v4`, which
  `account::UserId` uses too.
- **`put_owned_watch` is create-only**, on `attribute_not_exists(pk)`, and takes only an id the API
  made; **`replace_owned_watch`** is on `attribute_exists(pk) AND #owner = :owner`, and answers
  `NotTheCallers` alike for a missing watch, another's or a v0.6 one, so no route can create at an
  id its caller chose or tell a free id from another's. GET /watches filters the one `WATCHES`
  query by owner.
- **`infra/owner.example.json` holds no `userId`**: T04-S02's steps have Terry add the id
  `POST /login` returned, and **T05-S01 has Terry read the owner item back the day he puts it.**
- **A user is made with its identity item as the commit point** (`account`, PR #70); a refused
  identity put is read back before anything is deleted, so an SDK retry of a landed put never
  deletes the user it points at. **The API MUST read only the user its caller's identity points
  at, and answer 404 otherwise**, since `user(id)` cannot tell a leftover user item from a real
  one. **An identity pointing at a missing user is an error.** A time zone is checked for shape in
  the store, and against the IANA database by `PATCH /users/{id}`.
- **An identity item's read error holds no attribute's name and no serde text**, so a Clerk id
  never echoes through it.
- **E0.7-T01-S01's research is `docs/research/clerk.md`** (PR #71), and D106 is Terry's call on it.

## D109: agentspace narrowed the host's role

**agentspace's keeper, 2026-12-02**, as ItineraryWatch's keeper relayed it: agentspace's card #0283,
which D45 waited on, was applied to ItineraryWatch's host at 8:46pm EST, in a gap between
turns the architect agreed to. Nothing was replaced, stopped or started.

- **The host's role holds two inline policies**, for the SSM agent and CloudWatch's agent metrics,
  in place of `AmazonSSMManagedInstanceCore`. **It can no longer read SSM Parameter Store**
  (`ssm:GetParameter`, `GetParameters` and `GetParametersByPath` are denied, by IAM's simulator),
  and still allows the session actions every connection to the host needs.
- **The instance metadata's hop limit is 1**, down from 2.
- **D45's rules stand unchanged**: no agent MAY use the host's role, and every command that could
  reach AWS MUST run with `AWS_EC2_METADATA_DISABLED=true` and no other credential. D46's rule
  that nothing of ItineraryWatch's MAY be kept in Parameter Store stands too.

## D110: T02's merges keep the deployed checks working until T04

**The architect, 2026-12-03**, writing v0.7's T02 brief. Every push to `main` deploys (D50), and
the deployed stack still checks each configured search on its own schedule, whose input is
`{"search": n}`, an index into `ITINERARYWATCH_SEARCHES`, until E0.7-T04-S01 replaces the schedules
with the dispatcher and the queue. Nothing in v0.7's epic said how T02's and T03's merges keep that
running, so a checker that took only SQS messages would have broken the next morning's checks.

- **Each of T02's and T03's merges MUST leave the deployed checks, the notifier's run,
  `check-run.yml`, `history-show.yml` and `summary-run.yml` working as they do today**, on the
  deployed stack's triggers, roles and environment.
- **The checker MUST still take the schedules' `{"search": n}`**, as well as an SQS event, until
  E0.7-T04-S01 removes the schedules and the searches' variable; T04-S01 removes the index path in
  the same change.
- **What T04 configures MUST be inert until then.** The checker invokes the notifier at the day's
  last check only when its environment names the notifier, which T04-S01 sets; a function MUST NOT
  call an action its deployed role lacks before T04 grants it.
- **The notifier and the history function MAY read the day's searches from the watches once T02
  merges**, since Terry's v0.6 watch holds the same two searches the variable lists; any
  permission that read needs MUST already be in their deployed roles, or the read waits for T04.

## D111: What v0.7's E0.7-T02-S01 settled

**The architect, 2026-12-03**, accepting the dev lead's calls in PR #72 (`api-lambda`, merged as
0153a97), within D104, D106 and D108. Terry MAY overrule any of them.

- **`nbf` and `iat` MUST be present** in a session token, as Clerk's always are
  (`docs/research/clerk.md`), and are checked with `exp` against the same 5 seconds' skew.
- **`kid` is not read**: one public key is configured, and a token not signed by it fails its
  signature check. A key rotation at Clerk is a configuration change.
- **A login whose token has no valid `email` claim answers 401**, logged as refusal `email`.
- **A method a path does not answer gets 405 with `Allow`, before authentication.**
- **The demo page is at `/`** (D106), not `/demo`.
- **A time zone is matched in any case and stored in the IANA database's spelling**, from the
  database compiled into the binary (`jiff`'s bundled tzdb), so the answer does not depend on the
  Lambda image's files.
- **A configuration the function refuses fails the invocation**, so API Gateway answers its own
  500, and the log names the variable.
- **`api-lambda` uses `checker_lambda::dynamodb_config`** for now; a later story MAY move that
  helper to `store`.
- **`MemoryAccountStore::user_for_identity` MUST answer an error for an identity whose user is
  missing**, as the trait and `DynamoStore` do (D108); PR #72's review found it answers `Ok(None)`.
  E0.7-T02-S02's PR fixes it, with a test.
- **For E0.7-T04-S02**: a first login can make about five DynamoDB calls, each bounded at 15
  seconds, which together can pass API Gateway's 29-second integration timeout, so T04-S02 MUST
  set the function's timeout and the calls' bounds to fit it; and the PEM key in the function's
  environment MUST keep its newlines.

## D112: What v0.7's E0.7-T02-S02 settled

**The architect, 2026-12-03**, accepting the dev lead's calls in PR #73, merged as f749cf6
(`dispatcher-lambda`, the checker's queue path, and the notifier and history function reading the
watches), within D104, D108 and D110. Terry MAY overrule any of them.

- **A queued check's order is fixed**: a message naming an id no watch holds is dropped, unread and
  unclaimed; then the attempt is claimed, and a lost claim reads nothing; then the check, with its
  item last. **Only an invocation that stored the day's check MAY ask whether the day is done**,
  and it reads the watches again before asking, so that a search added during a read does not
  start the notifier early. A check stored as `AlreadyChecked` after a won claim leaves the day to
  the backstop.
- **The checker invokes the notifier only when `ITINERARYWATCH_NOTIFIER` names it**, asynchronously
  with `{}`. **E0.7-T04-S01 MUST set that variable to the function's name, not its ARN.**
- **A queued check whose outcome is an error fails its invocation**, so its message goes to the
  dead-letter queue (D104). The schedules' `{"search": n}` path is unchanged, and never claims or
  invokes (D110).
- **The dispatcher's message** is `{"searchId": "<id>"}`, grouped by cruise line, deduplicated by
  `<day>-<id>`, sent ten to a batch.
- **The dispatcher MUST fail its invocation when it queued fewer messages than the day's
  searches**, after sending every one it can, so that a lost search shows as an error and not as a
  success. PR #73 answers success; **E0.7-T04-S01 makes this change**, before the dispatcher is
  deployed.
- **The notifier refuses, with `Refused::Watches`, when the watches cannot be read**, before any
  claim or send.
- **A search's place in the notifier's and history function's answers, and in the owner's alert, is
  its order by id**, so Norwegian's search now comes before Celebrity's, and **the alert shows the
  watch's URL** for a search (the least in byte order, D108), not `cdk.json`'s.
- **The history function pages ten searches at a time** in id order, with `{}` or
  `{"after": "<id>"}`, and answers a `next` id when there are more; an `after` that no watch holds
  is accepted. `history-show.yml` reads the first page.
- **No role needed a new action**: reading the watches is one `Query`, which the notifier's and
  history function's deployed roles already hold.
- **For E0.7-T04-S01**: the comment above `NOTIFIER_*` in `app_stack.py` counts the watches as
  listed once, and a day's run now lists them twice; 900 seconds still fits, but **the comment and
  its test MUST be brought up to date**.

## D113: What v0.7's T03 settled

**The architect, 2026-12-03**, accepting the dev lead's calls in PRs #74 (owner-only sends, merged
as 66ac92f) and #75 (the API's watches, merged as 91ed122), and the reviews' points, within D99,
D101, D103, D104, D108 and D110 to D112. Terry MAY overrule any of them.

**The notifier (E0.7-T03-S02, PR #74):**

- **An owned watch is emailed to its owner at their user item's address**, read with one `GetItem`
  through `account::AccountStore::user`, which the notifier's deployed role already holds; a v0.6
  watch is decided exactly as before and reads no user item.
- **A day whose every send failed is `send_failed`**, for a watch and for the owner's alert alike;
  one send that worked keeps it `sent`. A day recorded as `sent` before this, with every send
  failed, still reads as `sent`. A notifier built before PR #74 cannot read a `send_failed` day,
  which matters only if `main` is reverted past it.
- **An owned watch whose user is missing or unreadable is an `error`, left unclaimed**, every day
  until it is put right, so `summary-run.yml` fails for it daily; the other watches are still
  decided.

**The API's watches (E0.7-T03-S01, PR #75):**

- **One 404 answers a malformed id, a v0.6 watch's slug, a free id and another user's watch**,
  with identical headers and body. A v0.6 watch is never listed, shown or changed through the API.
  A caller with no user gets `[]` from `GET /watches`, 409 `no_user` from `POST /watches`, and
  404 from `/watches/{id}`. An unreadable watch item is left out of the list.
- **A watch's JSON is `{"title", "searches": [{"cruiseLine", "url"}]}`**, and an answer adds its
  `id`, never its owner. `POST` answers 201 with `Location`, `DELETE` 204. **`PATCH` is partial**:
  a title, searches or both, nothing else, and searches replace the whole list; the watch is read
  first, so a 404 comes before a 400. A UUID collision on create answers 500.
- **A search URL MUST be on its line's site, hold no whitespace or control character, be at most
  2,048 bytes, and pass `canonical_search`**, which makes no request. A watch holds at least one
  search and at most one a line (D2). A title is 1 to 100 characters, not only spaces, with no
  control character (D99); Unicode's format characters, such as bidirectional overrides, are let
  through, since only the owner sees a title.
- **A search no watch held before the write is queued at once** through `dispatcher-lambda`'s
  `Queue` and message (D112), with its queue's URL from `ITINERARYWATCH_QUEUE_URL`. **The write is
  the commit point**: a failed send is logged by search id and code and the answer is unchanged,
  and the next day's dispatcher queues the search. A title-only `PATCH` and a `DELETE` queue
  nothing. Within SQS's five-minute deduplication, a search created, deleted and created again
  waits for the next day.
- **The API MUST NOT queue a search from 23:40 UTC to midnight**, leaving it to the next day's
  dispatcher, so that no API-queued check crosses midnight UTC (D101): a check stored for one day
  after midnight would find that day done and start the notifier, which would decide the new day
  before any of its checks. **As a guard, E0.7-T04-S01 MUST make the checker invoke the notifier
  only while the UTC day is still the one it checked.**
- **Two `PATCH`es of one watch at once can lose one's change**: a replace is conditional on the
  owner, not on the version read. With one owner a watch, this is accepted; a later epic MAY add
  a version condition.
- **`POST /watches` is not idempotent**: a client that retries after a timeout can make a second
  watch. Accepted for v0.7's demo.
- **For E0.7-T04-S02**: a `POST` or `PATCH` makes the identity read, a whole `WATCHES` query that
  can page, a `PutItem` and a `SendMessageBatch`, each bounded at 15 seconds, which together can
  pass API Gateway's 29 seconds, as D111 found for a first login; T04-S02 MUST fit them to it.
- **Accepted under invite-only use**: a caller can tell from the answer's time whether some watch
  already holds a search, and an invited user can cause a cruise line to be read on demand, as
  D104's "queued at once" intends.

## D114: Clerk's production application, as Terry set it up (the dad's step replaced by D119)

**Terry, 2026-12-04**, walked through it one step at a time by the architect: the first row of
v0.7's "What Terry provides" (before E0.7-T04-S02) is done. These values are configuration, not
secrets (D3, D106).

- **ItineraryWatch has a Clerk application of its own**, with one production instance on
  `itinerarywatch.com` and no use of its development instance. **No other Clerk application MAY be
  used for ItineraryWatch.** It is on Clerk's paid plan, $240 a year (Terry, 2026-12-04).
- **The issuer is `https://clerk.itinerarywatch.com`**, the Frontend API's URL, as D106 expected.
- **The publishable key is `pk_live_Y2xlcmsuaXRpbmVyYXJ5d2F0Y2guY29tJA`**, as Clerk shows it,
  with no base64 padding.
- **The public key is RSA, 3,072 bits, for RS256**, and matches the one key in
  `https://clerk.itinerarywatch.com/.well-known/jwks.json` on 2026-12-04:

  ```text
  -----BEGIN PUBLIC KEY-----
  MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEA2kyq6lXQeWjHxPc4j8RR
  auIsurTpJkWiCAIfoQKdce/ypf1riBoftEQXr6Tj+BkIbMp8YEoHIYJ3DZ+oEjV0
  NtKu1L5Uv3xsXTicOadSkvE4FO/mTMWNqt/+UZpt/hkkfxFxf/YS8paDdvQCskJu
  OAnVJl+9sD8v8KQ8WN/mcn1SwhZD9uI9dXwdHJPPnxv3bMvdayFLOxsWS+xCottK
  eU+aoCp0l7rLLPwslEoFrm6prUFiuxi9AWvRrECu0pvzSSPEkn0s4CLSKID/Yt70
  jzUJ+xZxtwcG5elU1OhgviVdT3eBQSbQmmVGUovxkdk1dSHTUN/V/pCuywmheTBr
  cs3s9KoD1gcSJazNuLNlb4bKnGMxTe9akurNKUxbHDgcIPXwz2O8bY71KZrkYz8N
  hZ2T8e3k0u++pBdSNnDnmCMqqQ/FyxOQeoLm3mDKPXBQY3AXmvMs4pA6oEJPNzf/
  ezZ9kxWdc4/btPE7mvNHKPd5sMyo3yeRTOswdiWvhxQBAgMBAAE=
  -----END PUBLIC KEY-----
  ```

- **DNS**: Clerk's five CNAMEs (`clerk`, `accounts`, `clkmail`, `clk._domainkey`,
  `clk2._domainkey`) and the `_dmarc` record are in Cloudflare, DNS only, and Clerk verified them.
  They held exactly the values the new instance asked for before the walk-through, and were kept.
- **Sign-in**: email with a password, verified by a code, and Google. **Sign-up is invite-only**,
  with no allowlist. **The session token carries `"email": "{{user.primary_email_address}}"`**
  (D106). **The Account Portal's fallbacks** after sign-up, after sign-in and after a logo click are
  `https://api.itinerarywatch.com/`.
- **Google's OAuth client is Terry's own**, in a new Google Cloud project, a web client whose one
  redirect URI is `https://clerk.itinerarywatch.com/v1/oauth_callback`, with the scopes `openid`,
  `email` and `profile`; its secret is kept in Clerk only. **The app stays in Google's Testing
  status**, since publishing needs a home page and a privacy policy that ItineraryWatch does not
  have before v0.8: **only a Google account on its test-user list can sign in with Google**, and
  **E0.7-T05-S01 MUST have Terry add his dad's Google account to that list** before the invitation,
  or his dad signs up with a password. v0.8 MAY publish it.
- **No invitation is sent before E0.7-T04-S02's deploy**: production refuses `localhost`, and an
  invitation lapses after a month. **T04-S02's steps for Terry MUST start with inviting himself**
  and signing in once alone (D106); his dad's invitation comes in T05.

## D115: The API's certificate is Terry's, made before the deploy, and the stack imports it

**The architect, 2026-12-04**, on E0.7-T04-S02's dev lead's plan. This changes what v0.7's "What
Terry provides" puts after T04's deploy; Terry MAY overrule it.

- **Why:** CloudFormation waits for a DNS-validated certificate it makes, while the validation's
  CNAME is Terry's to add in Cloudflare, and `deploy.yml`'s job stops at 30 minutes with the
  stack still updating. A deploy MUST NOT wait on a step of Terry's.
- **Terry requests the certificate for `api.itinerarywatch.com` in `us-east-2` from his laptop**,
  with DNS validation, adds its validation CNAME in Cloudflare, DNS only, and waits for it to be
  issued. It is outside CloudFormation, and his to keep. **He gives the architect only its id**,
  the UUID after `certificate/`, never its ARN, which holds the account id (D92).
- **The id is context, `apiCertificateId`, in `infra/cdk.json`.** The stack builds the ARN from its
  own account and region and imports it. **With no id, the stack makes the HTTP API with no custom
  domain**, deployed and unreachable, its default endpoint off; with one, it adds the domain, its
  mapping and an output naming the domain's regional target. A malformed id fails synthesis.
- **After the deploy with the id, Terry adds the CNAME `api`** pointing at that target, DNS only.
  The validation CNAME moves from T05's row to before E0.7-T04-S02's merge; the `api` CNAME stays
  after T04's deploy.

## D116: The deploy writes the `api` CNAME itself, with a Cloudflare token only it holds

**Terry, 2026-12-04: "I hate being in the loop."** The architect's call on it; Terry MAY overrule
it. It replaces D115's last step, where Terry added the CNAME `api` by hand after T04's deploy.

- **Terry makes one Cloudflare API token, once**, from the "Edit zone DNS" template, limited to the
  zone `itinerarywatch.com`. **It MUST be stored only as the repository secret
  `CLOUDFLARE_API_TOKEN`**, and the zone's id, which is not secret, as the repository variable
  `CLOUDFLARE_ZONE_ID`.
- **No agent MAY hold, read, print or ask for the token**, on the host or anywhere else, as D43
  holds for AWS. Only `deploy.yml`, which runs for pushes to `main` alone, reads it.
- **After the stack deploys, `deploy.yml` reads the stack's output naming the custom domain's
  regional target, and creates or updates the one CNAME `api.itinerarywatch.com`** to point at it,
  DNS only. It MUST NOT touch any other record. It MUST NOT print the token, and the step's log
  names only the record and its target.
- **With no `apiCertificateId`, or no token, the step is skipped with a notice**, and the deploy
  succeeds. A failed Cloudflare call MUST fail the job, so a wrong record is never silent.
- **It is built in E0.7-T04-S02.** If the token is not in place by S02's merge, Terry adds the
  CNAME by hand once, as D115 said, and the next deploy keeps it.

## D117: What v0.7's T04 settled

**The architect, 2026-12-04 and 2026-12-05**, on E0.7-T04-S01 (#76) and E0.7-T04-S02 (#77, and
the architect's #78 and #79), their reviews and their deploys. Terry MAY overrule any of them.

- **The checks run from the queue** (#76): the per-search schedules and `checkerSearches` are gone.
  The dispatcher runs at 10:00 UTC and queues the day's searches on `itinerarywatch-checks.fifo`,
  one message group a cruise line. The checker takes one message at a time, at most two at once.
  Its dead-letter queue takes a message after one receive, its visibility timeout is 5,400
  seconds, and it keeps messages 1 day, its dead-letter queue 14.
- **A failed check MUST NOT hold its cruise line's queue**: the checker sets a failed message's
  visibility to 0 before it returns the failure, so the message reaches the dead-letter queue in
  seconds and the line's next search runs. **A checker that dies without returning still holds the
  line for up to 5,400 seconds**; that residual is documented, and accepted.
- **The checker's reserved concurrency is 5**: the trigger's two, a hand run, and AWS's advice of
  at least 5. A throttled message is a lost check, since it is received only once.
- **The dispatcher fails its run** when it queued fewer than the day's searches (D112), and when a
  watch cannot be read or holds a URL the API would refuse, **after every readable watch's searches
  are queued**: one bad item MUST NOT cost the others their day. Its log gives counts, never a URL
  or an address.
- **The notifier's backstop runs at 12:00 UTC**, and synthesis refuses `checkerScheduleTime` after
  11:45. **The checker invokes the notifier only while the UTC day is the one it checked** (D113),
  and drops unread a message sent on an earlier UTC day.
- **Hand runs** (`check-run.yml`): `{"list":"searches"}`, then `{"searchId": …}` for each. They skip
  the attempt claim and never invoke the notifier.
- **The API function has no reserved concurrency**: the stage's throttle, 10 requests a second with
  bursts of 20, guards cost. **A request's calls stop at 20 seconds**, the function at 25 and API
  Gateway's integration at 29 (D111).
- **The domain is context**, `apiDomainName`, and Clerk's authorized parties default to its origin.
- **The policies:**
  - **`DomainCertificatesAdd`** allows `apigateway:AddCertificateToDomain` on `/domainnames` and
    `/domainnames/*`; **`DomainCertificatesRemove`** allows `RemoveCertificateFromDomain` on
    `/domainnames/*` only. Both are unconditioned, since neither action has a condition key.
    **Remove MUST stay**: CloudFormation's update and delete of a domain call it, and a rollback
    without it leaves the stack in `UPDATE_ROLLBACK_FAILED`.
  - **The execution policy holds no ACM action on a certificate** (`Certificates` and
    `OwnCertificates` were dropped): since D115 no stack makes one, and the tag-held delete would
    have reached Terry's own, which carries `project: itinerarywatch`. `acm:RequestCertificate`
    is still in `itinerarywatch-cfn-exec`'s `UnscopedInRegion`, unused; it SHOULD be dropped the
    next time that policy is applied for another reason.
  - **`ApiTags` allows `POST`** (#78): API Gateway authorizes the tags of an HTTP API it is making
    as `POST` on `/tags/*`, which no registry schema lists. #77's deploy was refused it and rolled
    back cleanly to #76's state.
  - **`ApiTagActions` allows `apigateway:TagResource` and `UntagResource`** on `/apis/*` and on
    domains, unconditioned (#79): #78's deploy made the API, then was refused `TagResource` on its
    stage as it was made. The stage's schema lists both; #77's test had taken them for no IAM
    action. **A test of the registry schemas' permissions is not proof that a deploy will pass**,
    and a story that adds a service SHOULD expect a refused deploy or two.
  - **`itinerarywatch-cfn-exec-2` is at IAM's limit of five versions**: the next change to it MUST
    first delete its oldest version that is not the default.
  - `test_workflows.py`'s rule against `vars.` in a workflow that assumes a role allows exactly
    `vars.CLOUDFLARE_ZONE_ID`, in `deploy.yml` only (D116).
  - Applied by Terry on 2026-12-05: `itinerarywatch-boundary` v3, and `itinerarywatch-cfn-exec-2`
    v3 to v5.
- **A story whose branch holds another story's branch merged in conflicts once the first is
  squash-merged.** When the merged tree is the second branch's own, as `git merge-tree
  --merge-base <first's head> main <second>` shows, the architect records `main` as a parent
  without changing the tree, and merges.
- **The deploys:** #76's (95553c5) succeeded at 10:18pm EST on 2026-12-04. #77's and #78's were
  refused and rolled back to #76's state. #79's (3601653, run 47488823783) succeeded at about
  1:35am EST on 2026-12-05, and its CNAME step created `api` pointing at the domain's regional
  target, DNS only (D116). **For a minute or two after the domain was made, it served API
  Gateway's default certificate**, and then Terry's. Read once from the host: `GET /` answered 200
  with the page, `GET /watches` 401, an unknown path 404, and `DELETE /` 405 with `Allow: GET`.

## D118: The architect writes no code; a dev lead on the host does

**Terry, 2026-12-05, a standing order: "Use a dev lead on EC2, don't code direct in an architect
session."** It follows T04, where the architect wrote #78 and #79 itself.

- **The architect MUST NOT write or change code, tests, infrastructure or workflows itself**,
  however small or urgent the change, a fix to a failed deploy included. **Each such change MUST be
  made by a dev lead on the agentspace host** and its subagents, on a branch and a PR the architect
  reviews and merges (D50).
- **When no dev lead is running, the architect starts one for the change**, on the keeper's lease
  as for a turn, with a brief. A dev lead kept running until its turn's deploy is green SHOULD be
  the default, so that a failed deploy has someone to fix it.
- **The architect still writes `docs/decisions.md`, the handoffs, `scripts/milestones.json` and
  the briefs**, and merges and records, as before.

## D119: Terry's dad waits for v1.0

**Terry, 2026-12-05, in T05's demo: "Skip dad we'll handle him after we're at 1.0."** It replaces
D114's requirement that E0.7-T05-S01 have Terry add his dad's Google account to Google's test
users before his invitation.

- **No step of v0.7 MAY add Terry's dad to Google's test users, invite him in Clerk, or verify his
  address in SES.** v0.7's demo is Terry and a second user at an address of his own (the epic).
- **His dad is set up after v1.0**, when Google's OAuth app MAY be published and SES MAY have left
  its sandbox (D114); the epic that does it says how.

## D120: v0.8's questions, settled with Terry

**Terry, 2026-12-05**, asked one at a time by the architect, after his word on 2026-12-05 to move on
to v0.8 Web app. This settles the questions
[docs/handoff-v0.7-to-v0.8.md](handoff-v0.7-to-v0.8.md) put, and D67's open point on a time with a
zone. [docs/epics/v0.8.md](epics/v0.8.md), "The design calls", says each in full.

1. **The demo makes a throwaway watch on the web, beside Terry's real `2028-01 (Caribbean)`**, with
   the same two search URLs, then changes and removes it. Same URLs are the same search ids (D108),
   so it makes no new request to either line. The real watch is left as it is. Terry chose the
   architect's recommendation. Not chosen: deleting and remaking the real watch, as the roadmap's
   demo sentence reads; only opening the real watch.
2. **The demo's summary is a rehearsal step's**, sent to the owner only (D97), carrying the new
   sailing links. Its sailings are real ones, so a link opens that sailing's real history page,
   which does not show the rehearsal's simulated change. **The first real summary's links are
   checked when one arrives**, as v0.4 and v0.5 checked their first scheduled runs. Terry chose
   the recommendation. Not chosen: waiting for a real change; the API serving the rehearsal's
   table.
3. **The frontend is Workers static assets (D40), built and deployed by `deploy.yml` from GitHub
   Actions** on each push to `main`, after CI built and checked the same sources on the PR. Terry
   first raised Cloudflare Pages, for its builds ("will take recommendations"), and chose this on
   the architect's case: Workers has the same builds, and is where Cloudflare points new static
   sites; CI builds the frontend for its linters anyway; one workflow deploys the API and the
   frontend together. **Terry makes a second Cloudflare API token once**, held as D116's is.
   **Not chosen:** Pages; Workers Builds.
4. **Sign-in on the web goes through Clerk's Account Portal** at `accounts.itinerarywatch.com`,
   which already serves password, the email code, Google and invitations (D106, D114), and returns
   the user to the web app. The web app uses Clerk's official JavaScript package, pinned, for the
   session and its token only. Terry chose the recommendation. Not chosen: Clerk's sign-in form
   mounted in the app; the community `svelte-clerk` wrapper.
5. **A sailing's history is readable only by a signed-in user one of whose own watches holds a
   search that has listed it**, at any time. Anyone else gets the one 404 D113 gives a missing
   record. Terry chose the recommendation. Not chosen: any signed-in user; no sign-in.
   - **Terry, asked this question: "Want one pull per night per URL. Multiple watches can be
     attached to that pull".** It restates the design as it stands, which v0.8 MUST keep: each
     distinct search, by its canonical id, is read once a UTC day (D66, D104, D108), however many
     watches hold it. **The history page and every v0.8 route read only the table, and MUST NOT
     make a request to a cruise line.**
6. **A time with a zone, such as a check's, is shown in the user's stored time zone, the one their
   emails use (D96); with none stored, in the browser's, labelled with its abbreviation.** The
   settings page offers to store the browser's zone. Terry chose the recommendation. Not chosen:
   always the browser's; stored or UTC, as the emails do.
7. **A summary stays plain text, and each sailing's line is followed by its history page's URL on
   a line of its own**; each line's section keeps its search URL (D96). Terry chose the
   recommendation. Not chosen: a multipart email with an HTML part.
8. **Caching:** a sailing's history is sent `private` with a `max-age` that ends at the next
   scheduled check (D83); users, watches and anything that depends on a watch stay `private,
   no-store` (D104); the frontend's scripts and styles have hashed names and a year's `immutable`
   cache; its `index.html` is `no-cache`. No shared cache MAY store a per-user response. Terry
   chose the recommendation. Not chosen: no caching at all.
9. **v0.7's demo page is removed before v0.8's demo**: the web app goes live with the page still
   up; Terry points Clerk's Account Portal fallbacks at `https://itinerarywatch.com/`; then a story
   removes the page, `GET /` on the API answers 404, and the API's own origin leaves the allowed
   `azp` origins. The demo runs on the web app alone. Terry chose the recommendation. Not chosen:
   removing it after v0.8 is accepted.
10. **Google's OAuth app is published in v0.8.** Terry chose this over the architect's
    recommendation, which was to wait for v1.0. **v0.8 adds a privacy policy page beside its
    signed-out home page**, its text Terry's to approve, and **Terry submits the app for
    publishing** from Google Cloud's console. **D119 stands**: his dad's set-up still waits for
    v1.0.
11. **The frontend is type-checked with the latest TypeScript 7.x (D28), with no `svelte-check`.**
    Terry chose this over the architect's recommendation, which was to pin the latest TypeScript
    `svelte-check` supports if it could not run on 7. **So a `.svelte` component's script is not
    type-checked**, and the architect's call that follows from it is in the epic: a component holds
    markup and wiring only, and its logic lives in `.ts` modules, which are.
12. **Cards #74 and #75 are folded into v0.8**: #75's stale input description in `summary-run.yml`
    in T01, and #74's cold start measured in T01, its fix, if any, put to Terry with the numbers and
    built in a later turn. Terry chose the recommendation. **The measurement is timed HTTPS
    requests from the host only**: no agent MAY read CloudWatch (D43, D45), so the function's own
    init time is read only if Terry reads it himself. The architect's question had said otherwise,
    and corrected it to Terry.

## D121: Epic v0.8's stories, proposed

**The architect, 2026-12-05**, after D120.

- **v0.8's description is in [docs/epics/v0.8.md](epics/v0.8.md)**: eleven stories in five turns, one
  of them dropped if Terry chooses no fix for #74, with its plan block, proposed and awaiting
  Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42) and D120, each of
  which Terry MAY overrule; the epic gives them in full:
  - **The frontend is Svelte 5 on Vite, in `web/`**, with its own `package.json` (D77), a small
    router of its own in TypeScript, and no SvelteKit.
  - **Two new API routes**: `GET /sailings/{line}/{ship}/{date}`, a sailing's versions and what
    changed between them, and `GET /sailings?watch={id}`, the sailings a watch's searches have
    listed, with each search's latest check.
  - **CORS is answered by API Gateway's own configuration**, for `https://itinerarywatch.com` only.
  - **The summary's sailing URL is built from a configured web origin**, which the stack sets.
- **No turn starts until Terry approves it** (D18, D42), and the `v0.8` milestone starts only then.

## D122: Epic v0.8 is approved

**Terry, 2026-12-05**: "Approve v0.8". This approves [docs/epics/v0.8.md](epics/v0.8.md) and its
plan block as D121 proposed them, with every design call in it.

- **v0.8's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its eleven stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.8` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 20.5 hours (D107): the architect adds it to `scripts/milestones.json` once the
  keeper gives the cards' numbers.
- **v0.7's epic card stays In Progress, and its `v0.7` milestone keeps running**, until Terry
  accepts v0.7 after step f ([docs/handoff-v0.7-to-v0.8.md](handoff-v0.7-to-v0.8.md)). Each
  milestone counts only its own epic's cards.
- **No turn starts until Terry says so.** T01's dev lead starts once the keeper has made T01's plan
  lease and told agentspace's architect (D1); its milestone is added, and its cards move to In
  Progress, only once the dev lead is running and its model and effort are checked (D82, D94).
- **Correction, 2026-12-05**: D121 and this decision first said ten stories; the epic's rows and its
  plan block hold eleven, as the keeper found when it made their cards. **v0.8's cards are epic
  card #76, in In Progress from 6:45pm EST, and story cards #77 to #87 in Ready For Work**: T01
  #77 to #80, T02 #81 to #83, T03 #84 and #85, T04 #86, T05 #87. The `v0.8` milestone is added
  with them.

## D123: The `v0.7` milestone leaves swimcoach before v0.7 is accepted

**Terry, 2026-12-05, through the keeper**: remove v0.7 from the swimcoach updates. This replaces
D122's rule that the `v0.7` milestone keeps running until he accepts v0.7.

- **The `v0.7` entry MUST be removed from `scripts/milestones.json` before the keeper sends `stop`
  for `ItineraryWatch` / `v0.7`**, as rule 3 of "Releases and turns in an agentspace project"
  requires. The `v0.8` and `v0.8-T01` milestones keep running.
- **v0.7's epic card, #29, stays where it is.** Only the milestone changes: v0.7 is still accepted
  on Terry's word after step f ([docs/handoff-v0.7-to-v0.8.md](handoff-v0.7-to-v0.8.md)).

## D124: E0.8-T01-S03's three calls on the summary's sailing links

The architect's calls on PR #81, which E0.8-T01-S03's dev lead put to it (D121's rule that a dev
lead asks rather than decides).

1. **A sailing's history URL MUST be on a line of its own right after the sailing's heading line**,
   before a changed sailing's indented differences, for a new, a changed and a removed sailing
   alike. That is the epic's "each sailing's line is followed by its history page's URL".
2. **A set but malformed `ITINERARYWATCH_WEB_ORIGIN` MUST fail the notifier's invocation**, as D111
   does for the function's other variables, rather than send summaries without links. A typo would
   then stop a day's summaries and the owner's alert, so **E0.8-T03-S02, which sets the value in the
   stack, MUST check it in a CDK test with the same rules** (`https`, a host that is a name, no
   path, query or fragment), so that a bad value fails CI and never reaches a deploy.
3. **The origin check MUST refuse an uppercase scheme, an IP address, a non-ASCII host and a
   whitespace-only value.** The one origin it is for is `https://itinerarywatch.com`, so a
   stricter check costs nothing.

**The ship's path segment MUST be encoded the same way everywhere a sailing's page is named**:
every UTF-8 byte of the name but RFC 3986's unreserved characters as `%` and two uppercase
hexadecimal digits. E0.8-T01-S02's route and the web app's page MUST decode what this encodes.

## D125: E0.8-T01-S02's sailing history, keyed per user in the browser's cache, and the shared history accepted

The architect's calls on two points E0.8-T01-S02's reviewer raised, put to it by the dev lead.

1. **`GET /sailings/{line}/{ship}/{date}` MUST take `?user=<the caller's user id>`**, the id `POST
   /login` returns, and **MUST answer the one 404 (D113) when it is missing or is not the
   caller's.** A browser's HTTP cache does not key on `Authorization`, so without it a `private`,
   `max-age` answer cached for one user could be served to the next user of the same browser
   profile until 12:00 UTC. With the user's id in the URL each user's answer has its own cache key,
   and D120, 8's caching stands. `Vary: Authorization` was refused because a Clerk session token
   lives 60 seconds and would defeat the cache; `no-store` was refused because it drops D120, 8.
   The id is the service's own user id, never a Clerk id, and it MUST NOT be logged.
2. **A sailing's shared history MAY show that some other search reads it.** A version's last read,
   the versions after the caller's own listing was removed, and the sailing's latest version are
   shared across every search, by design (D10, D11). A user can then see that a sailing is still
   read by a search that is not theirs, never whose search or its URL. This is accepted, as D113's
   signals are: D120, 5 governs who may read a history, not what a history holds.

## D126: E0.8-T01-S01's calls on the web app's deploy

The architect's calls on PR #83, which E0.8-T01-S01's dev lead put to it.

1. **The web app MUST deploy in a job of its own in `deploy.yml`**, `needs:` the AWS job, with
   `contents: read` only, no OIDC token and no AWS credential. `configure-aws-credentials` exports
   the deploy role's keys to every later step of its job, and the web build runs the code of
   hundreds of npm packages, which MUST NOT run holding them. The epic's "step" did not mean one
   job.
2. **Wrangler MUST run at `WRANGLER_LOG=warn`, with `WRANGLER_WRITE_LOGS=false`, and every line it
   prints MUST pass through `web/scripts/deploy.ts`'s redactor**, which replaces email addresses
   and 32-character hexadecimal ids. The repository is public, so its deploy log is too, and
   Cloudflare's own error text is printed verbatim.
3. **The Cloudflare token holds exactly Account › Workers Scripts › Edit and Zone
   `itinerarywatch.com` › Workers Routes › Edit**, and MUST NOT hold "User Details Read" or any DNS
   permission. Cloudflare's "Edit Cloudflare Workers" template MUST NOT be used: it grants far more.
   A refused deploy adds only the one permission the refusal names.
4. **`_headers` is generated at build**: one `public, max-age=31536000, immutable` rule per hashed
   file and no wildcard, `no-cache` on every page, a CSP of `default-src 'none'` with only what the
   app loads, and HSTS for a year without `includeSubDomains`, since Clerk's subdomains are
   Clerk's.
5. **The Worker is `itinerarywatch-web`, with `workers_dev` and `preview_urls` off**, so the custom
   domain is the only address that serves the app. Its custom domain makes its own DNS record. In
   CI, wrangler silently replaces an apex A, AAAA or CNAME, so **an instance's apex MUST hold none
   of those before its first web deploy**. `itinerarywatch.com`'s held none at 8:51pm EST on
   2026-12-05, and Terry keeps it clear.
6. **`webOrigin` is stack context in `cdk.json`, checked at synthesis**, as the stack's other
   context is, and **both workflows run `npm ci --ignore-scripts`**.

## D127: The function answers the web app's CORS preflight with `204` (an `OPTIONS /{proxy+}` route was tried and did not work)

**Found after E0.8-T01-S01 deployed**: one preflight from the host at 9:24pm EST on 2026-12-05,
`OPTIONS /watches` with `Origin: https://itinerarywatch.com` and no token, was answered `405` by the
function, with API Gateway's CORS headers added. The stack's only route is `$default`, which catches
`OPTIONS` too, so API Gateway forwards a preflight to the function rather than answering it, and a
browser refuses a preflight that is not `2xx`. **Every call from the web app with a token would fail.**

- **The HTTP API MUST have an `OPTIONS /{proxy+}` route with no integration**, so that API Gateway
  answers each preflight itself from its CORS configuration (D126). The function MUST NOT answer
  `OPTIONS` while that route works: a preflight then never runs it, and never waits on its cold
  start (#74).
- **Correction, 2026-12-05: no AWS page documents a route with no integration.** AWS's CORS page
  says to add an `OPTIONS /{proxy+}` route that requires no authorization and to attach an
  integration to it, and that the route outranks `$default`; it does not say what API Gateway does
  with a preflight on a route that has none. **The preflight sent after the deploy is the proof,
  not the documentation.**
- **If that preflight is not `2xx`, the fallback is the function answering `OPTIONS` with `204`**,
  in a PR of its own, with the route removed. API Gateway puts its CORS headers on the function's
  answer, as it did on the `405`, so that is certain to work. Attaching the `$default` integration
  to the route was refused as the fallback: whether API Gateway would then still answer a preflight
  itself is undocumented too.
- **Result, 9:53pm EST on 2026-12-05: the route did not work.** After PR #84's deploy, a preflight
  and an `OPTIONS` with no `Origin` were both answered `405` by the function, the preflight with
  API Gateway's CORS headers, so the route with no integration does not keep `OPTIONS` from it.
  **The fallback is adopted: the function MUST answer `OPTIONS` with `204`**, before
  authentication, with no body, on every path it routes, an unknown path staying the one `404`
  (D113), and the route is removed. API Gateway adds the CORS headers. The paragraph above that
  says the function MUST NOT answer `OPTIONS` held only while the route was meant to work.
- **No IAM change was needed for the route**: `itinerarywatch-cfn-exec-2`'s `HttpApiChildren`
  statement allows `apigateway:POST` on `/apis/*/*`, which covers creating a route and, with
  `apigateway:DELETE`, removing it. The fallback needs none either.
- **It is E0.8-T01-S01's own work, finished in a second PR on card #77**, since S01 was to deliver
  CORS for the web origin. It MUST merge before E0.8-T02-S01, the first story whose calls carry a
  token. After its deploy, one preflight from the host MUST answer `2xx` with
  `access-control-allow-origin: https://itinerarywatch.com`.

## D128: API Gateway hands the function a path already percent-decoded

**Found from the host on 2026-12-05, with no token**: `GET /%77atches` at 9:54:42pm EST was
answered `401`, so `%77` had been decoded to `w`, and `DELETE /users/a%2Fb` at 9:55:30pm EST was
answered the function's `404`, not the `405` that `/users/{id}` answers before authentication, so
`%2F` had been decoded to a segment break. The function's router decodes nothing. **HTTP API's
payload 2.0 delivers `rawPath` already decoded, reserved characters included.**

- **The function MUST NOT percent-decode a path segment again.** E0.8-T01-S02's sailing route
  takes `{ship}` as API Gateway gives it. D124's encoding stands: the summary encodes the ship's
  name once, and API Gateway decodes it once.
- **A ship whose name holds `/` cannot be reached by the sailing route**: API Gateway turns its
  `%2F` into a segment break, and the path gets the one 404 (D113). No ship of either line's has
  one, and this is accepted. A later line whose ships do MUST NOT be added without a design call
  on it.
- **Every request an agent sends to the deployed API MUST be one the architect approved.** The
  `DELETE /users/a%2Fb` request was not, though it carried no token and could change nothing.

## D129: The API's cold start is fixed with a warming invocation every 3 minutes (#74)

**Terry, 2026-12-05**, choosing among the four fixes in
[docs/research/cold-start.md](research/cold-start.md) (E0.8-T01-S04): "Warming ping". The finding:
a cold start adds about 500 ms to the server part of a request (cold 501 to 558 ms, warm 15 to 51
ms), and the environment was kept for 5 minutes of quiet and lost by 6, so at the family's traffic
nearly every first call of a visit is cold.

- **E0.8-T02-S03 MUST build an EventBridge Scheduler schedule, `rate(3 minutes)`, that invokes
  `itinerarywatch-api`**, and the function's answer to it. **A ping MUST NOT be logged as a failed
  request**: today a payload that is not an API Gateway event is a `400` with a log line, which
  would be about 14,400 lines a month of noise. How the function answers it is that story's call.
- **The story MUST check the deploy policy against the policy files before it builds** (D47). The
  research infers that no change is needed; if one is, the story MUST say so at once, since
  `itinerarywatch-cfn-exec-2` is at IAM's limit of five versions (D117).
- **After its deploy, it MUST measure again with the research's method**, sampling 4, 6 and 10
  minutes of quiet, and add the result to `docs/research/cold-start.md`.
- **Provisioned concurrency, more memory and less work at start are not built.** A cold call after
  a deploy, on a burst, or after Lambda replaces an environment is accepted.

## D130: v0.7 Accounts is accepted

**Terry, 2026-12-06**: "Accept v0.7", after step f
([docs/runs/v0.7-accounts.md](runs/v0.7-accounts.md)): on 2026-12-06 both searches were read at
10:00am UTC with no changes, and the watch moved to his user was decided under its new id, quiet,
with both searches healthy and nothing failed.

- **v0.7's epic card, #29, leaves In Progress for Ready For Review**, moved by the keeper as Bot
  (D21), and card #73 goes to Ready For Review with it. **Completing them is Terry's.**
- **The `v0.7` milestone was already stopped** on his word (D123), so nothing changes in
  `scripts/milestones.json`.

## D131: v0.8's cap is raised to 32.2 hours

**Terry, 2026-12-06**: "cap 32.2". The `v0.8` milestone's cap, 20.5 hours by D107, is raised to
32.2 hours. By 12:39pm EST it had used 15.42 hours with 4 of its 11 stories done, about 11 of them
idle (overnight, and waiting on Terry), and T02 to T05 need about 16.75 hours by D107's rule. The
turns' caps are unchanged: `v0.8-T02` is 3.75 hours, its budget of 150 minutes plus half.

## D132: Agents draft all policy text in full, for Terry's approval

**Terry, 2026-12-06**: "You can draft all policy text for my approvals." **Every policy text**
(v0.8's privacy policy, and any terms, consent-screen wording or notice later) **MUST reach Terry
as a complete draft**, written by the story's writer and checked by the architect, with each choice
he must make proposed rather than left as a gap, such as the contact the privacy policy names.
**No policy text MAY merge without his approval** (D121), which this does not change.

## D133: E0.8-T02-S03's calls on the warming ping

The architect's calls on PR #88, which D129 left to the story and its dev lead put to it.

1. **The ping MUST be exactly the one-key JSON object `{"warm":true}`, answered with `null`.** The
   schedule invokes the function asynchronously, so the answer is discarded. Any other event that
   is not API Gateway's keeps today's `400` and its log line, a near miss included.
2. **The ping is answered after the function's configuration is checked**, so a misconfigured
   deploy writes an error line naming the variable every 3 minutes. That is accepted as a signal:
   nothing alarms on it, but it is there for whoever looks.
3. **The API function's asynchronous retries MUST be 0**, as the dispatcher's and the notifier's
   are, so that a failing ping is not run three times. API Gateway's synchronous calls are not
   affected.
4. **Lambda's own `START`, `END` and `REPORT` lines are written for each ping**, about 14,400 a
   month, within the 30 days' retention. They are accepted.

**The SDK clients are still built for each request**, so an authenticated request in a warm
environment still opens a connection to DynamoDB. D129 accepts this; building them once per
environment is the next lever, if the re-measurement shows it matters.

## D134: The privacy policy is approved as drafted

**Terry, 2026-12-06**: "approved", of the privacy policy E0.8-T02-S02 drafted (PR #87), sent to
him in full with its seven proposals (D132):

1. **The contact is a `privacy@` address at the domain, received by Cloudflare Email Routing** and
   forwarded to a destination Terry picks, which MUST NOT be written down anywhere. Setting up
   Email Routing is Terry's; until he does, the policy's line that Cloudflare forwards that mail is
   not yet true. The apex held no MX and no SPF record on 2026-12-06, so its records clash with
   nothing.
2. **A user's account is removed by hand on request**: the account, its watches and their
   summaries' records, the Clerk account, and the address's registration with SES.
3. **A copy of a user's records is given on request.**
4. **Search URLs and the shared history are kept indefinitely** after an account is removed (D10).
5. **Before a change to how a user's address or Google data is used, the operator emails each user
   and asks for their agreement.**
6. **The operator is unnamed.** Terry MAY name Sixbucks Solutions LLC if Google's reviewer asks.
7. **Effective 2026-12-06.**

**The address goes into the page and `web/README.md` in one commit on PR #87, after this
approval**, and #87 merges after E0.8-T02-S01, with a link to `/privacy` on every page.

## D135: E0.8-T02-S01's calls on signing in on the web

The architect's calls on PR #89, which E0.8-T02-S01's dev lead put to it.

1. **The web app uses `@clerk/clerk-js` 6.50.1 through its `no-rhc` build** ("no remotely hosted
   code", made for Clerk's browser extension SDK), about 836KB against the default's 1.5MB. It
   loads no script from Clerk's servers, so the CSP's `script-src 'self'` holds; sign-in itself,
   and any bot check it needs, runs on Clerk's Account Portal, not in the app. **Clerk does not
   document `no-rhc` for a web app, so every upgrade of the package MUST re-check that the build
   still exists and that a real sign-in still works**, before it merges.
2. **The CSP adds Clerk's Frontend API to `connect-src`, and `blob:` to `worker-src`**, as Clerk's
   page on CSP headers lists, and nothing else.
3. **`POST /login` is sent once per page load that has a session**, at the cost of one extra call
   a load, so that a user's address follows Clerk's on every visit.
4. **"Sign in" returns the user to the page they were on.**
5. **The web app never shows the user's address**, and a failed `POST /login` leaves the Clerk
   session as it is, so that a retry needs no new sign-in.

**A real sign-in is untested until E0.8-T05-S01's demo**, as the epic requires: no agent MAY sign
in to Clerk.

## D136: Email Routing and Google's consent screen are live

**Terry set both up on 2026-12-06**, walked through by the architect, who checked each page from
his screenshots before he saved it.

1. **Cloudflare Email Routing receives `privacy@itinerarywatch.com`** and forwards it to the
   destination Terry chose, which MUST NOT be written down anywhere (D134). The catch-all is off,
   so no other address at the domain receives mail. **A test message to `privacy@` reached its
   destination on 2026-12-06**, so the privacy policy's line that Cloudflare forwards that mail is
   now true.
2. **Google's consent screen (Google Auth Platform) is set for the domain:**
   - **Branding:** the app name ItineraryWatch, no logo, the home page `https://itinerarywatch.com/`,
     the privacy policy `https://itinerarywatch.com/privacy`, no terms of service, and one
     authorized domain, `itinerarywatch.com`, which also covers Clerk's callback on
     `clerk.itinerarywatch.com`.
   - **Data Access:** `openid`, `.../auth/userinfo.email` and `.../auth/userinfo.profile`, all
     non-sensitive, and no sensitive or restricted scope. This matches what the privacy policy
     says Google shares.
   - **Audience:** External, and **published, In production**, so the family's own Google accounts
     can sign in, not only listed test users.
3. **A logo MUST NOT be added** without a decision here: on a published app it starts Google's
   brand verification. **A sensitive or restricted scope MUST NOT be added** without one either,
   since it starts Google's app verification and changes what the privacy policy says.
4. **The Google Cloud project's own name and id are not shown to users** and are not recorded here.

**Signing in with Google is untested until E0.8-T05-S01's demo**, as with Clerk's sign-in (D135).

## D137: E0.8-T03-S01's calls on the watch pages

The architect's calls on PR #91, which E0.8-T03-S01's dev lead put to it.

1. **`invalid_body`'s words, "ItineraryWatch could not read that form. Reload the page and try
   again.", apply on every route**, `/settings`' `PATCH /users/{id}` included.
2. **A page MUST NOT tell a 404 from other failures by its words.** `Result`'s failure MUST carry
   whether the answer was the one 404 (D113), as a `notFound` flag, so that changing a sentence can
   never change what a page does. E0.8-T03-S02 adds it, once #91 is merged, and moves the watch page
   and the sailing page onto it.
3. **A page gets its id by resolving `context.pathname` with the router again**, rather than from
   `PageProps`. Accepted as built.
4. **The `max-lines` rule of oxlint is off in test files**, as `max-lines-per-function` already
   was: a test file's length is its number of cases.
5. **The words are accepted as built**: the six 400 sentences in `web/src/api.ts`' `WORDS`, and a
   check's sentence, such as "Checked for 2028-12-01, read 2028-12-01 10:00am: 1 sailing found.".
6. **A browser zone with no abbreviation in `Intl`'s `en-US` short names is labelled with its GMT
   offset**, such as `GMT+9`.

**A time in the user's stored zone stays unlabelled, and only the browser's zone is labelled**, as
D120, 6 reads; labelling both would be a new call for Terry, and was not made.

## D138: E0.8-T03-S02's calls on the sailing page and the web origin

The architect's calls on PR #92, which E0.8-T03-S02's dev lead put to it.

1. **The stack's `webOrigin` check is stricter than the notifier's**, and that is accepted: it
   refuses a single-label host, a last label that starts with a digit, a host over 253
   characters, a port and a trailing slash, which the notifier would accept. Whatever the stack
   accepts, the notifier and the API accept unchanged, so a bad value fails CI before a deploy
   (D124, 2).
2. **The lines are named "Celebrity Cruises" and "Norwegian Cruise Line" on every web page**,
   while a summary's section headings stay "Celebrity" and "Norwegian".
3. **`POST /login` still runs on a "Not found" sailing path**, as on every page load (D135, 3).
   No sailing call is made for it.
4. **A listing's days are labelled "(UTC days)"** (D76), since they sit beside read times shown in
   the user's zone.
5. **No Rust test pins that the notifier accepts each origin the stack accepts.** The architect read
   `summary::WebOrigin::parse` against the stack's pattern on 2026-12-06 and found it accepts
   `https://itinerarywatch.com`, the one value configured; a change to either check SHOULD add that
   test.

**Merging PR #92 turns on the sailing links in real summaries**, with the page they open in the
same merge. The first summary that carries them is checked when it arrives (D120, 2).

## D139: E0.8-T04-S01's calls on removing the demo page

The architect's calls, put to it by E0.8-T04-S01's dev lead before building.

1. **Clerk's publishable key is removed from the API end to end**, since the demo page was its only
   use: the function's `ITINERARYWATCH_CLERK_PUBLISHABLE_KEY`, its check, `Api::new`'s parameter,
   the stack's environment entry, the `clerkPublishableKey` context and its default, and the key in
   `fixtures/clerk/settings.json`. The web app keeps its own copy in `web/instance.json`. Keeping
   it unused was refused: dead configuration that the documents would have to explain.
2. **`/` becomes an unrouted path, so every method on it is the one 404** (D113), `OPTIONS /` and
   `DELETE /` included, as D127 has it for any path the function does not route.
3. **D106's exception for inline JavaScript ends with the page**: no inline script MAY remain in
   anything the API serves.
4. **A leftover `clerkPublishableKey` in the CDK context is ignored, not refused**, as
   `checkerSearches` is: `infra/README.md` says so, and a test pins it.
5. **The deploy MAY briefly answer 500**: CloudFormation can update the function's environment
   before its code, and the old code refuses a configuration with no publishable key for those
   seconds. At the family's traffic this is accepted, and no two-step deploy is made.
6. **PR #93 MUST NOT merge before Terry has saved Clerk's Account Portal fallbacks** at
   `https://itinerarywatch.com/`: otherwise an invitation or a sign-in from Clerk's own pages
   would land on the API's JSON 404. **Terry saved all three, after sign-up, after sign-in and
   after logo click, as `https://itinerarywatch.com/` on Clerk's Production instance at 5:28pm EST
   on 2026-12-06**, walked through by the architect from his screenshots.

## D140: A sailing is a top-level object with a UUIDv4 id

**Terry, 2026-12-06**, during v0.8's demo: "For URL's, I'd like sailings to be like watches. Top
level objects identified by GUID". This replaces the path D121 and D124 gave a sailing, the line,
ship and date in `/sailings/{line}/{ship}/{date}`, as D104 replaced slugs for users and watches.

- **A sailing MUST have a UUIDv4 id the service makes**, as a user and a watch do (D104). **Its
  routes MUST be `GET /sailings/{id}` in the API and `/sailings/{id}` in the web app**, and a
  summary's link MUST be `<web origin>/sailings/{id}`. `GET /sailings?watch={id}` MUST return
  each sailing's id.
- **The architect's design calls, each of which Terry MAY overrule:**
  1. **The id MUST be random, made the first time a search lists the sailing, and MUST NOT change
     after.** It MUST NOT be derived from the line, ship and date: a derived id, a UUIDv5 say,
     would not be a UUIDv4, and would let anyone who knows a sailing work out its URL.
  2. **Every sailing already stored MUST get its id in the same change**, by a one-time backfill,
     so that no page and no summary meets a sailing without one. The rehearsal's table gets its
     own ids the same way.
  3. **The old path MUST answer the one 404 (D113) once the change is live, with no redirect.**
     Only Terry's own summaries carry it, since SES is in its sandbox until v1.0, and a redirect
     would keep the line, ship and date route alive for one reader.
  4. **D125's `?user=` MUST stay on the new route**, for the same reason as before: the browser's
     cache does not key on `Authorization`.
  5. **An id MUST be checked by the one UUIDv4 parser D108 names**, and a malformed, a free or
     another user's sailing's id MUST answer the one 404, as a watch's does.
  6. **D124's rule for encoding a ship's name in a path no longer applies to a sailing's URL.**
- **Where it lands is Terry's call**: a further turn of v0.8, before his acceptance, or a story in
  v0.9. He chose v0.8's T06 (D141). **Step g of v0.8's demo is unchanged**: the first real
  summary, due from the notifier's 10:30am UTC run on 2026-12-07, carries the old path, and its
  links are checked as they are.

## D141: Sailing ids are v0.8's sixth turn

**Terry, 2026-12-06**: "v0.8, new turn T06", answering where D140 lands. v0.8 is accepted after
T06, not before.

- **T06 MUST be one story, E0.8-T06-S01, "Sailings by UUIDv4 id"**, with two implementers in
  parallel, one for `crates/` and `infra/` and one for `web/`, and one reviewer after both
  ([docs/epics/v0.8.md](epics/v0.8.md)). **One story, so that one merge and one deploy switch the
  store, the API, the summaries and the web app together**: split, a merge would leave the web app
  calling a route that is gone, or a summary linking to a page that is not there yet, which the
  epic's "Every merge deploys" rule forbids.
- **T06's milestone cap is 3.75 hours** (D107). **Correction, 2026-12-06: the `v0.8` milestone's
  cap stays at Terry's 32.2 hours (D131) until he says otherwise**, not the 24.25 hours this first
  said, which counted from D107's 20.5 and missed his raise. The architect proposed 35.95 hours,
  his 32.2 plus T06's 3.75. **Terry said "Cap 35.95" the same evening, then "feel free to cap at
  38, give it breathing room": the `v0.8` milestone's cap is 38 hours.**
- **The architect's design calls for it, adding to D140, each of which Terry MAY overrule:**
  1. **A sailing MUST get exactly one id even when two searches read it first on the same day**:
     the id and a lookup from the id back to the sailing key MUST be written on conditions that
     only one writer can meet, and a writer that loses MUST read the winner's id. The lookup's
     `pk` prefix MUST be added to `docs/history-table.md`'s list before anything writes it.
  2. **The backfill MUST run in the merge's own deploy, after the AWS stack and before the web
     app, and MUST be safe to run again.** How it runs is the dev lead's to propose to the
     architect.
  3. **A rehearsal's summary MUST link a sailing by the live table's id for the same sailing key**,
     as its links named the live page before; **a sailing the live table does not hold MUST get no
     link.** This replaces D140's "the rehearsal's table gets its own ids": whether that table
     holds ids is the dev lead's call, but no link MAY name one, since the web app reads the live
     table only.
  4. **The notifier MUST NOT send a link to an id it did not read from the store.** A sailing with
     no id, which the backfill and the checker leave none of, gets no link, and the run warns.
  5. **The deploy MAY briefly answer 404 to the web app's old calls**, between the AWS stack and the
     web app, as D139, 5 accepted a brief 500.
- **After T06's deploy, Terry checks it with the architect, one step at a time**: a sailing opened
  from his watch's page has `/sailings/<uuid>` for its URL; the email's old link answers the web
  app's 404 page; and a summary links by id, from a rehearsal step if one can be sent again, else
  the next day's run. The outcome is added to `docs/runs/v0.8-web-app.md`.

## D142: A sailing's versions stay numbered

**Terry, 2026-12-06**: "Watches, itineraries, and sailings should all be top level objects identified
by UUIDv4 in my opinion. Push back where needed." On the architect's push-back, he chose "Versions
stay numbered".

- **A watch already is one** (D104), and a user too; **a sailing becomes one in T06** (D140,
  D141).
- **An itinerary, in this design, is a sailing's version**: its days and stops as read, which never
  changes once written, and has no meaning without its sailing. **A version MUST stay numbered
  under its sailing**, `V#<nnnnnn>`, with no UUID and no route of its own, since its number already
  says its order and nothing links to one version alone. A link to one version, if one is ever
  wanted, names it under its sailing's id.
- **A cruise line's itinerary product**, such as "Ultimate Southern Caribbean" with its code, shared
  by many sailings, **is not modelled**, and no epic adds it: its codes differ by line and by
  sailing. A later epic that wants it MUST propose it on its own.
- **T06's story is unchanged by this.**

## D143: E0.8-T06-S01's calls on sailing ids and their backfill

The architect's calls on the plan E0.8-T06-S01's dev lead put to it before building, adding to
D140 and D141. **No IAM policy outside the stack changes.**

1. **A sailing's id is two items**: `SAILING#<sailing key>` / `ID`, beside its versions, holding
   `id` and `key`, and the lookup `SAILINGID#<uuid>` / `META`, holding the same. **The prefix
   `SAILINGID#` MUST be added to `docs/history-table.md`'s list** before anything writes it.
2. **Exactly one id, by D104's identity pattern**: a consistent read of the id item; if there is
   none, a random UUIDv4, the lookup put on `attribute_not_exists(pk)`, then the id item put on
   the same condition as the commit point. A writer that loses reads the winner's id and deletes
   its own lookup. **A read by id MUST answer the one 404 unless the id item names the same id**,
   so a leftover lookup never resolves.
3. **`history::record_check` makes the ids**, for every sailing a read check lists, before its
   other writes, in the live table and the rehearsal's alike. No link MAY name a rehearsal id
   (D141, 3).
4. **The backfill is a function of its own, `itinerarywatch-sailing-ids`**, with its own role
   under the boundary, holding `Scan`, `GetItem`, `PutItem` and `DeleteItem` on the data table
   alone. It takes `{"backfill":true}` only, finds every sailing by its first version, makes the
   ids it lacks by point 2, and answers counts only. Giving the checker a third payload was refused:
   it would add `Scan` to the checker's role.
5. **`deploy.yml` runs it in a job of its own**, `needs:` the AWS deploy, assuming
   `itinerarywatch-github-history`, whose `InvokeFunction` list gains the function. **The web app's
   job MUST need it**, so the web app goes live only on a store where every sailing has an id. It
   runs on every deploy, finding nothing to do after the first; a later story MAY remove it. **The
   job MUST NOT set an `environment:`**: the role trusts the subject of a run on `main`, and an
   environment would change it.
6. **`GET /sailings/{id}` answers the sailing's body with its `id`**, and **`GET /sailings?watch=`
   gives each sailing's `id`, or `null` for one with none**, which the web app shows unlinked.
7. **The notifier reads each link's id from the live table's id item**, for a day's run and a
   rehearsal step alike; a sailing with none gets no link and the run warns (D141, 4).

## D144: PR #95's calls, and step g checks id links

The architect's calls on three points E0.8-T06-S01's dev lead put to it with PR #95.

1. **A failed read of a sailing's id in the notifier MUST leave that sailing unlinked, and the
   summary MUST still be sent**, as for a sailing with no id (D141, 4), the reviewer's suggestion.
   A link is optional, and a summary MUST NOT wait on one: built as first proposed, a throttled
   read would have held a watch's summary until the 12:00 UTC backstop, and an unreadable item
   every day. **The run's warning MUST tell a failed read from a missing id.**
2. **PR #95 merges on 2026-12-06 EST, before the notifier's run at 10:30am UTC on 2026-12-07.**
   **Step g of v0.8's demo changes rather than waiting**: the first real summary's links are
   checked as id links, `/sailings/<uuid>`, which checks T06 on a real summary as well. This
   replaces D140's "its links are checked as they are". The old links in summaries already sent
   answer the web app's 404 page, as D140, 3 accepted.
3. **After the deploy, Terry's check** (D141) **uses rehearsal steps 1 and 2 and then the summary
   run's `2`**: each link names the live table's id for the same sailing.

The dev lead's other calls are accepted: the backfill stops at its first store error and fails its
job, keeping the ids it made, and re-running the deploy finishes it; the web app refuses a sailing
whose answer names another id; and a `?watch=` answer whose `id` is neither a UUIDv4 nor `null`
fails.

## D145: A sailing's id stays a UUIDv4, not a UUIDv7

**Terry, 2026-12-06**, during T06's check, asked whether a UUIDv7 suits a sailing, since one is a
line, ship and departure underneath. On the architect's advice he said "v4 is fine".

- **A sailing's id MUST stay a random UUIDv4** (D140, D143). A UUIDv7's leading bits are when the
  id was made, not anything of the sailing: for the 19 sailings the backfill gave ids, the same
  second. Its use, keeping a B-tree's inserts together, does not apply to DynamoDB, which hashes
  its partition keys, and nothing sorts or queries sailings by id. **It would also split D108's one
  UUIDv4 parser** for no gain.
- **An id derived from the sailing**, a UUIDv5 or a hashed UUIDv8, stays refused as D140, 1 has
  it: anyone who knows a sailing could work out its URL.

## D146: v0.8 is accepted, with step g due

**Terry, 2026-12-06**: "Accept, g due", answering whether v0.8 is accepted once T06's record
merges, with the first real summary's links still to check.

- **v0.8 is accepted when the PR that records T06's check merges.** T06's check passed by about
  8:52pm EST: a sailing opens at `/sailings/<uuid>`, the old path answers the web app's 404 page,
  and a rehearsal's summary links by the live table's id and leaves a sailing the live table lacks
  unlinked.
- **Step g stays due** (D144, 2): the first real summary's id links are checked when one arrives,
  and the record is brought up to date then. It does not reopen v0.8.
- **Then, as D84 has it**: the keeper moves epic card #76 out of In Progress; the `v0.8` milestone
  is removed from `scripts/milestones.json` before the keeper sends its `stop`; and moving story
  cards #77 to #88 to Completed is Terry's.
- **Correction, Terry, the same evening**: "0.8 is approved when all tickets move to Completed.
  Will click approve after the merge lands." **v0.8's acceptance takes effect when Terry moves its
  cards to Completed** on the board, after the record's PR merges, not on the merge itself. The
  `v0.8` milestone and epic card #76 wait for that. **Terry approved it on the board at 9:06pm EST
  on 2026-12-06**: epic #76 and cards #77 to #88 are in Completed, as the keeper saw, so **v0.8 is
  accepted**, and `v0.8` is removed from `scripts/milestones.json` for the keeper's `stop`.

## D147: v0.9's questions, settled with Terry

**Terry, 2026-12-06 and after**, asked one at a time by the architect, after v0.8's acceptance
(D146). This settles the questions [docs/handoff-v0.8-to-v0.9.md](handoff-v0.8-to-v0.9.md) put.
`docs/epics/v0.9.md`, "The design calls", says each in full once it is written.

1. **Admins are marked in Clerk, and an admin sees `/admin`.** Terry: "I'd add a field or scope on
   clerk for admins and admins can see `/admin`", in place of the architect's recommendation, an
   owner page at `/owner` shown only to the user the `OWNER` item names.
   - **A user is an admin when their Clerk user's public metadata says so**, set by Terry in
     Clerk's dashboard, and **the session token carries it as a custom claim** beside D106's
     `email`, so the API reads it with no call to Clerk. Public metadata is set from Clerk's
     dashboard or Backend API only, never by the user. The claim's exact name and shortcode come
     from Clerk's documentation in the story that adds it.
   - **The web app's `/admin` and the API's admin routes MUST answer only a caller whose token
     carries the claim**; to anyone else, signed in or not, they MUST give the one 404 (D113), so
     that no one else can tell they exist. Each user still sees only their own records; an admin's
     page shows the instance's own state (failing searches, alerts, the checker's limits).
   - **More than one admin MAY exist.** People still see only their own watches and sailings.
   - **This ties who is an admin to Clerk**, which D104 otherwise hides behind ItineraryWatch's own
     ids; moving to another identity provider would mean marking the admins again there. Accepted.
2. **`/admin` lists every search the instance checks**, failing ones first, each with its cruise
   line, its URL, its latest check (when it was read, and `read` with its count of sailings or
   `failed` with its D9 reason), its last successful day, and the day it started failing if it is
   failing now. Terry: "Searches aren't owned. They have 1+ watches attached, one per user", on
   the architect's worry that listing every search would show an admin other users' data.
   - **A search belongs to no user**: it is shared by every watch that holds its URL (D108, D120,
     5), so listing it shows no one's records. **`/admin` MUST NOT show which users or watches
     hold a search, nor any watch's title or any address.**
   - **A search no watch holds is not checked, and is not listed.** No history beyond the latest
     check and the last success is shown; a sailing's own page holds that.
3. **Every admin gets the failure alerts.** Terry: "yes, every admin should get alerts. In reality
   that'll probably be me but this gives options."
   - **`POST /login` MUST copy the admin claim (1) onto the caller's user item**, set or cleared on
     every login, and **the notifier MUST email every user whose item marks them an admin**, each
     at their own address and in their own time zone (D96, 5), since the notifier cannot ask Clerk.
   - **The `OWNER` item is retired**, with its hand-put step in the setup (D104, D113). The epic
     says how the owner's day and the alert state carry over.
   - **An admin whose claim Terry removes in Clerk keeps getting alerts until they next sign in.**
     Accepted at the instance's scale.
4. **One instance-wide setting: how often the admins are reminded while a search keeps failing**,
   every day, every N days from 2 to 30, or never, **7 by default**, stored in the table and
   changed by any admin on `/admin`. Terry: "recommendation approved". **The first failing day, a
   change of reason and the recovery are always sent**, a day's alerts in one email, as D96, 4
   has them. Not chosen: a setting per admin, which would track each search's last alert per
   admin.
5. **`/admin` shows each cruise line's use today, read only, and offers one live control: pausing
   a line.** Terry: "recommendation approved".
   - **Per line:** the searches it checked today, the requests they made and how long they took,
     and the fixed safety caps on a read (D57, D89), which stay in code.
   - **A paused line's searches are not queued**, from the next day's dispatch, with no deploy;
     a summary says each was not checked (D9), and `/admin` shows them paused, not failing.
   - **No cap on a line's searches a day** (D104: "no silly config limits"), and the checker's
     parallelism and pace are not settable.
6. **The repository holds no instance's values.** Terry: "recommendation approved".
   - **Every value that differs between instances and is not a secret MUST come from one JSON
     value, the repository variable `ITINERARYWATCH_INSTANCE`**, read by the AWS deploy and the web
     build alike: the domain, the API's domain, the web origin, Clerk's issuer, public key,
     publishable key and Frontend API origin, the sender, the region, the checker's time, the API
     certificate's id and the repository's GitHub ids. **No code MAY default to Terry's values**;
     a missing value MUST stop synthesis or the build, naming it. Credentials stay repository
     secrets, as today.
   - **A committed `instance.example.json`, with `example.com` values, serves the tests and the
     setup documentation**, so a fork sets one variable and its secrets, edits no file, and merges
     upstream with no conflict over its own settings.
   - **The region becomes a value**; Terry's stays `us-east-2` (D39). **The `itinerarywatch` name
     prefix stays fixed**, since the scoped policies name it (D47), so an AWS account holds at most
     one instance.
   - **Terry's own values leave git** and are changed in the variable, not by a reviewed PR. The
     public ones stay on record in these decisions (D114 and after).
7. **The setup documentation is proved by Terry setting up a fresh instance from it**, walked
   through one step per turn by the architect. Terry: "recommendation approved".
   - **Fresh accounts only**: a new member account in Terry's AWS Organization, a throwaway domain
     in a new Cloudflare account, a new Clerk application on its free plan, and a fork of this
     repository. Nothing of Terry's own instance MAY be used.
   - **Password sign-in only for the demo**; Google sign-in is documented, and optional.
   - **The demo passes when the fresh instance deploys, Terry signs in, makes a watch, and its
     first scheduled check runs.** The documentation ends with its teardown, which Terry runs.
   - **Its cost**, as put to Terry: about $10 for the domain and about 2 to 3 hours of his time
     over a sitting or two.
8. **The setup documentation MUST always install the scoped policies** (D47), the boundary and the
   execution policies, even in an AWS account that holds nothing else, so that a fresh instance
   runs exactly as Terry's does. Terry: "recommendation approved". **The policy files in the
   repository MUST match what is applied to Terry's account**, so that a fresh account starts at
   the current versions. **Before v0.9's first change to `itinerarywatch-cfn-exec-2`, Terry deletes
   its oldest version that is not the default** (D117), and **`acm:RequestCertificate` is dropped
   from `itinerarywatch-cfn-exec` in the same change** (D115, D117). Not chosen: CDK's default
   administrator role in a dedicated account.
9. **v0.9 removes the sailing-id backfill**: the function `itinerarywatch-sailing-ids`, its role,
   `deploy.yml`'s `sailing-ids` job and its function in `itinerarywatch-github-history`'s
   `InvokeFunction` list (D143, 4 and 5). Terry: "recommendation approved". The checker gives every
   new sailing its id, a fresh instance's table starts empty, and a sailing with no id is left
   unlinked with a warning (D141, 4). Its run stays recorded in `docs/runs/v0.8-web-app.md`.
10. **v0.9 removes the probe**: the `probe` crate, its function, the role
    `itinerarywatch-github-probe` (D51) and `probe-run.yml`. Terry: "recommendation approved". Its
    job, proving that AWS reads both lines (v0.2), is done, and the checker and `check-run.yml`
    read both every day. **That leaves Terry's own watch as the only January 2028 search**; he
    moves it to a later month on the web before its sailings sail, and the architect's handoff
    MUST carry that reminder until he has. The rehearsal replays recordings, and its dates stay.

## D148: Epic v0.9's stories, proposed

**The architect, 2026-12-06**, after D147.

- **v0.9's description is in [docs/epics/v0.9.md](epics/v0.9.md)**: eleven stories in five turns,
  with its plan block, proposed and awaiting Terry's approval.
- **The architect's design calls in it**, within the roadmap Terry approved (D42) and D147, each of
  which Terry MAY overrule; the epic gives them in full:
  - **The claim is `admin`, and only `true` makes an admin**; the API decides from the token alone,
    and `POST /login` answers `admin` and keeps an `ADMINS`, `USER#<uuid>` item that the notifier
    Queries.
  - **The settings are one item, `SETTINGS`, `META`**, its absence the defaults, which the
    dispatcher reads with a Query.
  - **A paused line's search is neither queued nor alerted on**, and its alert state is untouched.
  - **A check records `elapsedMs`**, for each line's time today.
  - **Four admin routes** under `/admin/`, and the web app's `/admin`.
  - **The admins' day keeps its `OWNER`, `DAY#` key**, and the `OWNER`, `META` item is read until
    T02-S02 merges, then deleted by Terry.
- **Its milestone cap would be 23 hours** (D107). **No turn starts until Terry approves it** (D18,
  D42), and the `v0.9` milestone starts only then.

## D149: Epic v0.9 is approved

**Terry, 2026-12-06**: "Approve v0.9". This approves [docs/epics/v0.9.md](epics/v0.9.md) and its
plan block as D148 proposed them, with every design call in it.

- **v0.9's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its eleven stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.9` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 23 hours (D107): the architect adds it to `scripts/milestones.json` once the keeper
  gives the cards' numbers.
- **No turn starts until Terry says so.** T01's dev lead starts once the keeper has made T01's plan
  lease and told agentspace's architect (D1); its milestone is added, and its cards move to In
  Progress, only once the dev lead is running and its model and effort are checked (D82, D94).
- **v0.9's cards are epic card #31**, the roadmap's placeholder for this epic since 2026-11-30, now
  carrying the epic's description and plan block and in In Progress, **and story cards #89 to #99**
  in Ready For Work: T01 #89 to #92, T02 #93 to #95, T03 #96 and #97, T04 #98, T05 #99. The `v0.9`
  milestone counts #89 to #99, as `v0.8` counted its stories only.
- **Before T01-S01 merges, Terry sets `ITINERARYWATCH_INSTANCE`** ("What Terry provides"), walked
  through one step at a time.

## D150: What v0.9's T01 settled

**The architect, 2026-12-06**, accepting the calls E0.9-T01's dev lead put to it with its four
PRs, #97 to #100, within D147 to D149. Terry MAY overrule any of them.

**The instance's values (E0.9-T01-S01, PR #100):**

- **`instance.example.json`, at the repository's root, holds the 17 keys** of
  `ITINERARYWATCH_INSTANCE`, under the names CDK's context used before, with `example.com` values,
  a key made for it, region `eu-west-1` and ids that are plainly not real. **Unknown keys are
  refused**, and a missing key or a malformed value stops synthesis or the build, naming it.
- **`webOrigin` MUST be `https://` and the `domain`**, and **the publishable key MUST name
  `clerkFrontendApiOrigin`**. The GitHub ids MAY be strings or numbers. **`apiCertificateId` is
  required and MAY be `null`**, for no custom domain (D115), and **`cloudflareZoneId` MAY be
  `null`**, so that the `api` CNAME step is skipped with a notice, as D116 skips it with no token.
- **The web app's custom domain stays declared in configuration**: the build writes the Worker's
  configuration, with its route, from the instance's `domain`, and `wrangler deploy` reads it with
  `--config`. `wrangler deploy --domain` was refused: its reviewer found it equivalent in the pinned
  wrangler, but a mistake there would surface only in the merge's deploy, which is the web app's
  only one.
- **`check-run.yml`, `history-show.yml`, `rehearsal-run.yml` and `summary-run.yml` MAY read exactly
  `fromJSON(vars.ITINERARYWATCH_INSTANCE).awsRegion`**, as their `AWS_REGION`, so that a fork in
  another region can run them; `test_workflows.py` pins it. Only `deploy.yml` reads the whole
  variable.
- **`githubOidcProviderExists`, `githubBranch` and `clerkAuthorizedParties` stay CDK context**,
  passed with `-c`, never written into `cdk.json`. `crates/Cargo.toml`'s `repository` stays this
  repository's, as package metadata.
- **Left for later stories:** the policy files keep `itinwatch` and `us-east-2`, as applied to
  Terry's account (D147, 8), and E0.9-T03-S02 decides how a fresh instance gets its own, with a
  story of its own if that needs code; E0.9-T03-S02 moves the READMEs' older runbooks that name
  Terry's domain and region; E0.9-T02-S02 changes `crates/alert/src/zone.rs`'s tests off
  `America/Denver`. **`web/src/pages/Privacy.svelte` names Terry's domain, region and contact**, and
  is his approved policy text (D132, D134), so how a self-hoster's page differs is his call.

**The probe and the backfill removed (E0.9-T01-S02, PR #98):**

- **`lychee.toml` excludes exactly `/.github/workflows/probe-run.yml`**, which five links in
  `docs/runs/` name: a record stays as it was written. Each such exclusion MUST name one removed
  file.
- **The deploy's two calls the policies do not allow are accepted**, as D53 accepted the first:
  `ec2:DescribeNetworkInterfaces` and possibly `logs:DeleteDataProtectionPolicy`, in
  CloudFormation's clean-up. A refusal there most likely leaves the resource behind rather than
  rolling back, and is decided if it happens.

**Admins from Clerk's claim (E0.9-T01-S03, PR #99):**

- **The claim's value is `{{user.public_metadata.admin}}`**, from Clerk's page on session token
  templates (`docs/research/clerk.md`).
- **The user item holds `admin` only while it is `true`**, so a user who is not an admin is stored
  exactly as before v0.9. **So `main` MUST NOT be rolled back past PR #99 once an admin exists**:
  that admin's login, user and watch routes would answer 500, and the notifier would fail their
  watches every day, until the attribute is removed by hand or `main` rolls forward.
- **The admin check answers the one 404 to a signed-out caller and a refused token too** (D147, 1),
  an admin's expired token included.
- **For E0.9-T02-S01:** an admin path MUST answer a method it does not serve, and an `OPTIONS`, just
  as an unknown path does, so that no one can tell it exists; and **`PATCH /admin/settings` SHOULD
  give each of `store::SettingsError`'s cases its own 400 code and words** (PR #97).
- **For E0.9-T02-S02:** the notifier MUST skip an `ADMINS` entry whose user is missing or not marked
  an admin, which closes the gap a login cut off between its two writes leaves.

## D151: v0.9's T01 cap is raised to 9 hours

**Terry, 2026-12-07**: "Cap 9 hours", on the architect's proposal of 6.5. By about 5:15am EST
`v0.9-T01` had used about 4 hours of its 3.75, about 3 of them waiting overnight for
`ITINERARYWATCH_INSTANCE` before its cards were moved to Needs Terry (D107), with three merges
and their deploys still to run.

- **`v0.9-T01`'s cap is 9 hours**, set by hand.
- **So `v0.9`'s cap becomes 28.25 hours** by D107, which counts a turn whose cap Terry set by hand
  at that cap: 23, less T01's 3.75, plus its 9.

## D152: T02's six design calls, before its implementers start

**The architect, 2026-12-07**, accepting the T02 dev lead's six recommendations, within D111,
D113, D127, D150 and the epic's design calls. Terry MAY overrule any of them.

- **The function MUST answer `OPTIONS` with `204` on every path, an unknown one included**, before
  anything else, so that a preflight never tells one path from another. This changes D127's "an
  unknown path staying the one `404`" for `OPTIONS` only. Answering `404` to `OPTIONS` on an admin
  path was refused: a browser refuses a preflight that is not `2xx`, so T03's `/admin` page could
  not call the API.
- **A method an admin path does not serve MUST answer the one `404`** (D113), with no `405` and no
  `Allow`, for every caller, exactly as an unknown path does. This narrows D111's `405` for admin
  paths only.
- **When the dispatcher cannot read `SETTINGS`** (the Query fails or the item is malformed), it
  MUST queue nothing and fail its invocation, logging that the settings could not be read and none
  of their content. No search is checked that day, and the users' summaries say no check ran.
  Queuing every search was refused, since it would un-pause a paused line.
- **When the notifier cannot read `SETTINGS`**, the users' summaries MUST still be decided and
  sent, a search with no check noted as it is now; the admins' alert MUST be held as with no admin
  (no email, the run warns), and **no search's alert state MAY be stored**, since the run cannot
  tell which searches are paused.
- **The notifier's read of `SETTINGS` lands in S03**, and S02 builds on it. A paused line's search
  with no check that day is summarised as "- Celebrity: not checked today (checks of this cruise
  line are paused)." in place of "no check ran today."; a paused line's search that was checked
  that day, queued before the pause, is summarised from its check.
- **`GET /admin/searches` decides failing from the checks, not the alert state**: a search is
  failing when its latest check failed, so a search shows as failing right after its check. The
  day it started failing is the first failed check's day after its last read, or its first
  check's day if it was never read. A search with no check is listed, not failing, with no latest
  check. The order is failing first, then by search id (D112).
- **`GET /admin/lines` counts today as the function's current UTC day** (D101): per line, the
  searches whose latest check is today's, the sum of their requests, and their time as the sum of
  `elapsedMs` when every one of today's checks carries it, else none. The caps are D57's and
  D89's, from the adapter crates' constants; if depending on an adapter crate would pull its HTTP
  client into `api-lambda`, the constants MAY move to a crate without one, and a test SHOULD tie
  each answer to its constant.
- **The API's queue-at-once (D113) MUST NOT queue a paused line's new search either** (D147, 5),
  a seventh call the dev lead put after the first six. In S03, a `POST` or `PATCH /watches` with a
  new search to queue reads `SETTINGS` with one Query, which the API's role holds, and only then;
  when the item cannot be read, that write queues nothing, logs it by code, and answers as it
  would have, so the next day's dispatcher decides. The write stays the commit point (D113).

## D153: T02-S02's five calls on alerts to every admin, one changed

**The architect, 2026-12-07**, on five calls the T02 dev lead made for E0.9-T02-S02, within D100,
D113, D152 and the epic. Four are accepted as made; the first is changed. Terry MAY overrule any of
them.

- **Changed: an alerting search's new state MUST be stored only when this run claimed the admins'
  day and every admin's email carrying its alert was accepted.** The dev lead proposed at least
  one. D100's rule is that no alert MAY be lost and a duplicate is accepted, and an admin whose
  send failed has lost it; so after any failed send the alerting states are not stored, and the
  next day alerts every admin again. The day itself is `sent` when at least one admin's email was
  accepted and `send_failed` when every one failed (D113's rule, unchanged). **Accepted risk:** an
  admin whose sends SES refuses every day makes every admin get the alert again daily until it is
  put right; the run's answer and log say which position failed.
- **With no admin, the day is not claimed and no search's state is stored**, alerting or not, as
  with no owner today; the next day decides again from the old states.
- **A paused line's search is not decided for the alert at all**, checked that day or not: no
  alert, no state written, and it is reported as paused. The users' summaries follow D152.
- **The rehearsal's watch sends to every admin**; with no admin it sends nothing and says so.
- **The notifier's answer names `admins` in place of `owner`**, with no address and no user id;
  recipients are positions in user-id order. `scripts/history_summary.py` and its tests follow.
  The owner record and its read are removed if that stays small; otherwise the PR MUST say they
  are left unused.

## D154: Terry becomes an admin during T02, before S02 merges

**Terry, 2026-12-07**, taking the architect's recommendation ("whatever you recommend").

- **Terry's Clerk step MUST be done before E0.9-T02-S02 merges**, not in E0.9-T04-S01 as the epic
  first had it: the session token's claims given `"admin": "{{user.public_metadata.admin}}"`
  (D150), his user's public metadata set to `{"admin": true}`, then one sign-in to the web app so
  that his login records him as an admin. **Why:** from S02's deploy on, the admins' alert goes to
  the admins only, and with none the day's alerts are held (D153), so the alerts would stop from
  S02's deploy until T04.
- **S02 MUST NOT merge until the architect has seen his admin recorded**, by a request it approves
  under D128 or by Terry's word that `/admin`'s routes answer him once S01 is deployed.
- **The `OWNER` item is deleted after S02's deploy**, as before. From his sign-in on, `main` MUST NOT
  be rolled back past PR #99 (D150).
- **Done, 10:08am EST on 2026-12-07**: Terry saved the claim and the metadata and signed in, and a
  count-only `Query` he ran on `pk = ADMINS` printed `1`, so his admin is recorded and S02 MAY merge
  in its turn. The count printed no user id.

## D155: What T02's S03 and S01 settled

**The architect, 2026-12-07**, accepting the T02 dev lead's and its reviewers' calls in PR #101
(E0.9-T02-S03, merged as 1c835e9) and PR #102 (E0.9-T02-S01, merged as e899316), within D152.
Terry MAY overrule any of them.

- **The API's queue-at-once reads `SETTINGS` before its 23:40 UTC hold-back check** (#101), so a
  write with a new search in the day's last 20 minutes reads the settings though it queues
  nothing, and an unreadable item logs `settings_unreadable` rather than `held_back`. Nothing is
  lost either way, and D152 asks only that a write with no new search never reads them.
- **A check's time comes from a monotonic clock** (`Clock::monotonic`), which defaults to none, so
  that a clock made of a closure, as the tests and the rehearsal use, stores no `elapsedMs`. The
  dispatcher's `searches` counts every distinct search and `paused` the skipped ones; it fails
  when it queued fewer than `searches - paused`.
- **A paused line's search is never failing in `GET /admin/searches`** (D147, 5): `paused` true,
  `failing` false and no `failingSince`, sorted with those that are not failing, still with its
  latest check and last read day.
- **Unreadable settings are a 500 on every admin route**, before any other read; so is a UTC day
  the clock cannot give. **An unreadable watch, or a URL its adapter refuses, is left out of
  `GET /admin/searches` silently**, as the dispatcher leaves it out of a day's queue.
- **Accepted: a caller with a token on an admin path costs one RS256 verification that an
  unknown path skips**, tens of microseconds. The status, headers and body are identical (D152),
  and the log names the admin route's pattern, which only the operator reads.
- **`api-lambda` depends on `celebrity` and `norwegian` directly for `GET /admin/lines`' caps**,
  pinned by a test; both, and their HTTP client, were already in its build.

## D156: What T02's S02 settled, and T02 is done

**The architect, 2026-12-07**, accepting the T02 dev lead's calls in PR #103 (E0.9-T02-S02, merged
as 914e2c9 at 10:55am EST, deployed green at 11:03am), within D150, D152 and D153. Terry MAY
overrule any of them.

- **An admin whose user item cannot be read keeps their place and counts as a failed send**, so no
  alerting state is stored that day (D153). An `ADMINS` entry whose user is missing or not an admin
  is skipped (D150). Admins are sent to in user-id order, each alone, in their own zone.
- **The order of the held cases is unreadable settings, then admins that cannot be listed, then no
  admin**; none claims the admins' day, sends or stores a search's state, and the searches are
  still decided with the defaults for the run's answer only. The answer's `admins.ok` is true only
  when every send was accepted, and null when none was tried. Unreadable settings and any failed
  admin send fail `summary-run.yml`; no admin warns only, as D153 has it, so a lasting no-admin
  state shows as a warning each day and not as a failure.
- **A changed reminder setting counts from the stored `lastTold`.**
- **The owner record, its reads and writes, its tests and `infra/owner.example.json` are removed**,
  with its step in `infra/README.md`. The claim's names (`claim_owner_day`, `OwnerClaim`,
  `OwnerDayRecord`) are kept, to limit churn, and the admins' day stays keyed `OWNER`,
  `DAY#<YYYY-MM-DD>`.
- **`summary-run.yml` SHOULD NOT be run by hand while a deploy that changes the notifier's answer
  is in progress**: it reads the answer with the new names, and the old notifier's would be
  refused.
- **T02 is done**: PRs #101, #102 and #103 merged and deployed green, cards #93 to #95 in Ready For
  Review, its dev lead archived and `v0.9-T02` removed from `scripts/milestones.json`. **Terry
  deleted the `OWNER`, `META` item by 3:25pm EST on 2026-12-07** (D154), with a conditioned
  `DeleteItem`, and a `GetItem` of its keys alone then printed nothing.

## D157: A fresh instance's policies are copies the guide makes, with its own region and qualifier

**The architect, 2026-12-07**, accepting the T03 dev lead's recommendation for E0.9-T03-S02, which
D150's "Left for later stories" left to it. Terry MAY overrule it.

- **`infra/policies/` stays exactly what is applied to Terry's account** (D147, 8), with
  `us-east-2` and `itinwatch` in it.
- **`docs/setup.md`'s step that creates the three policies MUST first make the instance's own
  copies in a scratch folder**, with one command for each shell, replacing `us-east-2` with the
  instance's `awsRegion` and `itinwatch` with its `bootstrapQualifier`, read from the same local
  instance JSON the bootstrap reads. **A check then prints how many of either string remain, which
  MUST be 0** unless the instance chose those values, and `create-policy` reads the copies. Its
  step for changing a policy later makes its copies the same way.
- **Why:** it needs no code, so T05 does not wait on a story of its own. Today both strings appear
  in the three files only as a region (in an ARN, a bootstrap role's or bucket's name, and two
  `aws:RequestedRegion` conditions) and as the qualifier, so a whole-string replacement is exact.
- **Accepted risk:** a later change to a policy file that used either string some other way would
  be rewritten silently. A tested script that renders the copies MAY replace the step in a later
  story, and SHOULD if T05 finds the step fails.

## D158: What T03 settled, and Terry's call on a fork's privacy page

**Terry, 2026-12-07, on the question D150 left him: "Yes, allow it".** A fork MAY serve his
privacy page, `web/src/pages/Privacy.svelte`, until it replaces it, **while its owner is its only
user**; it MUST replace it before anyone else is invited, and before a Google OAuth app is
submitted for publishing. `docs/setup.md` 8.2 and 8.3 and `web/README.md` say so (PR #105). The
page stays his approved text (D132, D134).

**The architect, 2026-12-07**, accepting the T03 dev lead's and its reviewers' calls in PR #104
(E0.9-T03-S01, merged as f09dacd at 3:48pm EST, deployed green at 3:56pm) and PR #105
(E0.9-T03-S02, merged as 17fe301 at 4:07pm EST). Terry MAY overrule any of them.

- **How a fork replaces the page stays documented, not built**: it writes its own text into that
  file on its `main`, and keeps its version when a merge from upstream conflicts. Taking the
  page's text from configuration MAY be a later epic's story.
- **`/admin` is the one "Not found" page to anyone but an admin, a signed-out visitor included,
  with no "Sign in"** (D147, 1), unlike `/settings`; a sign-in lost after the page is shown offers
  "Sign in" with the error and keeps what it showed. **No admin route is called unless the login
  said `admin: true`**, and any 404 or ended sign-in among the first reads is "Not found".
  Accepted: a non-admin at `/admin` sees a blank page until the session resolves, where an unknown
  path shows "Not found" at once; the bundle and the router are public, so it tells nothing new.
- **A first read that fails otherwise shows the "Admin" heading and the error in words**, with no
  partial lists. **A line's paused state follows the page's settings**, last read or stored, and a
  paused line's search is never shown failing (D155). After a change, one sentence states the
  whole stored item. The reminder is one select of every day, every 2 to 30 days, and never.
- **A time taken that is not known is said in words, never 0**, and the lines' day is shown as
  its UTC day, labelled (D152).
- **The guide's gaps, left for T05 to find or close**: the command that switches a fork's GitHub
  OIDC subject to its immutable form; five workflow messages that still point at "step 8 of the
  bootstrap in infra/README.md", which a table maps to `docs/setup.md` 3.3, since fixing the
  messages is a workflow change; whether Clerk's free plan allows invite-only sign-up; a `cdk
  deploy` of the deploy role's stack from a laptop without `cargo-lambda`; and the guide's
  PowerShell steps, checked by reading only.

## D159: The web app's data is not prebuilt into static pages

**Terry, 2026-12-12**, on the architect's recommendation. He asked whether, since the data is read
often and written rarely, the web app should be a static site rebuilt on every write.

- **The web app stays a static app over the API** (D13, D40): its HTML, CSS and JavaScript are
  built once and served from Cloudflare's edge, and each page reads its data from the API after
  sign-in. **No build MAY write a user's data into a static page.**
- **Why**:
  - **Every page that shows data is one user's or an admin's** (`/`, a watch, `/sailings/{id}`
    with the caller's searches, `/admin`). A static file holding it would be public, or need code
    at the edge that checks each Clerk token, which is a server again.
  - **A user's own write MUST show on the next page at once**, such as a new watch or a paused
    line; a rebuild per write adds a delay and a build pipeline. The daily checks write every
    search, so pages would be rebuilt at least daily anyway.
  - **At this instance's scale the reads cost little**: a few users reading small items through
    the API.
- **If reads ever cost too much, the first step SHOULD be caching an answer that is not
  personal**, such as at Cloudflare until the next day's check, rather than prebuilding pages.

## D160: API Gateway's service-linked role is made by hand, not by the deploy

**The architect, 2026-12-12**, on the T05 dev lead's recommendation, during part 2 of v0.9's demo.
Terry MAY overrule it.

- **A fresh account's first deploy failed** at 3:28pm EST: API Gateway makes the service-linked
  role `AWSServiceRoleForAPIGateway` on an account's first custom domain, and
  `itinerarywatch-cfn-exec` does not allow `iam:CreateServiceLinkedRole`. Terry's own account
  already had the role, so it never showed.
- **The setup guide MUST have the instance's owner make the role by hand**, with their own
  administrator credentials, before the first deploy (`aws iam create-service-linked-role
  --aws-service-name ops.apigateway.amazonaws.com`; "already exists" is fine). **The execution
  policy MUST NOT be widened for it**: the scoped policies stay as narrow as D47 asks, the role is
  AWS's own with a fixed policy, and the bootstrap is already a hand step.
- **A table left by a failed first deploy MUST NOT be deleted until the caller's account is checked
  to be the fresh one and the table is checked to hold no items**: `itinerarywatch-data` is also
  the name of every other instance's table.

## D161: Setting up an instance MUST be close to one values file and one command

**Terry, 2026-12-12 at 3:30pm EST**, about 90 minutes into part 2 of v0.9's demo, in his words:
"this deployment process is awful/unacceptable. We have CDK and Clerk has MCP and we need to make
this as close to a 'fill out one JSON file with domain name and click go' as possible. This like 90
minutes of my time is not okay. automation needs to do 99.9% of this".

- **Setting up an instance MUST be automated, from one values file**, as close to "fill out one
  JSON file and click go" as the accounts allow. **What stays by hand SHOULD be only what a person
  must do**: making the accounts, buying the domain, and paying.
- **The automation runs with the owner's own credentials, on the owner's computer or in the
  owner's fork**: D43, D45 and D116 still hold, and no agent holds a credential of an instance's.
- **Its inventory is part 2's walk**, recorded in `docs/runs/v0.9-owner-and-self-hosting.md`: the
  scoped policies, the CDK bootstrap and the deploy role, API Gateway's service-linked role (D160),
  the fork's variable and secrets, the certificate and every DNS record (Cloudflare's API), SES's
  identity, and the Clerk application's settings and keys. **Every value typed by hand in the walk
  caused a gap**, so no value the automation can read or derive SHOULD be typed.
- **It is the next epic's subject**, proposed by the architect and approved by Terry as every epic
  is (D20). How Clerk is set up (its Backend or Platform API, or its MCP server) is that epic's
  question, settled from Clerk's documentation.
- **v0.9's part 2 goes on** with the guide as it is, which is the evidence of what the automation
  replaces; the guide stays until the automation is proved.

## D162: The execution policy reads any event source mapping in `us-east-2`

**The architect, 2026-12-12**, on the T05 dev lead's recommendation, during part 2 of v0.9's demo.
Terry MAY overrule it.

- **Deleting the fresh instance's app stack failed** at 7:25pm EST on one resource, the checker's
  queue trigger (`AWS::Lambda::EventSourceMapping`): `lambda:GetEventSourceMapping` was refused on
  resource `*`. `itinerarywatch-cfn-exec-2` allows that action only on event source mapping ARNs,
  and CloudFormation's wait for the delete evidently asks for the mapping after it is gone, when
  Lambda checks the call against `*`. Terry's own stack has never deleted or replaced the trigger,
  so it never showed; it would show there on a stack delete or on a change that replaces the
  mapping.
- **`itinerarywatch-cfn-exec-2` MUST allow `lambda:GetEventSourceMapping` on resource `*`, held to
  `aws:RequestedRegion` `us-east-2`**, as `EventSourceMappingCreate` is. It reads and changes
  nothing, so it is accepted as a fourth gap beside D47's three; `infra/README.md` MUST state it and
  the policy tests MUST pin it. Every other event source mapping action stays as it is.
- **The fix is a story of its own, card #101, not part of v0.9's demo**, and Terry applies the new
  policy version to his account as D147 has it. Until then, an owner deleting an instance follows
  the guide's fallback: retain the trigger, then check that no event source mapping is left, and
  delete any that is.

## D163: What T05 settled

**The architect, 2026-12-12**, accepting the T05 dev lead's and its reviewer's calls in PR #108
(E0.9-T05-S01, merged as 714c8bd at 9:32pm EST). Terry MAY overrule any of them. Terry set up a
fresh instance from `docs/setup.md` in new accounts and tore it down, and every pass criterion of
the epic's part 2 was met; the record is part 2 of `docs/runs/v0.9-owner-and-self-hosting.md`.

- **D158's five gaps, as T05 left them:**
  - **Gap (a): A fork's OIDC subject**: a new fork's is already immutable. The guide's 3.1 checks
    it, and gives the call that switches it, which was not run.
  - **Gap (b): The workflow messages** that point at `infra/README.md`: card #102, one small
    workflows PR.
  - **Gap (c): Invite-only sign-up on Clerk's free plan: not proved**, because Terry's Clerk
    workspace is on a paid plan. **It is left unproved**, and the guide's 5.4 names Clerk's Pro plan
    as the fallback. D161's epic reopens how Clerk is set up.
  - **Gap (d): The deploy role's stack from a laptop without `cargo-lambda`: proved**, with `cdk
    deploy --exclusively`, which the guide's 2.8 now requires.
  - **Gap (e): The guide's PowerShell steps**: walked in PowerShell 7, and fixed where they failed.
- **The code fixes stay out of the guide's PR**: D160 is a hand step; D162 is card #101; the
  Workers token's Legacy permission is card #100.
- **A teardown step's delete MUST NOT share a paste with the check that guards it** (the reviewer's
  finding): each delete in the guide's section 9 runs only after its check has printed what it
  expects.
- **The guide's section 1.6 is left as it is** (its "2 to 3 hours" and its Clerk price), since
  D161's epic replaces the hand steps it estimates. The walk took about 4 hours 25 minutes of
  Terry's active time.

## D164: An address is verified in SES exactly as ItineraryWatch stores it

**The architect, 2026-12-13**, from the cause of v0.9's demo step 6 failing. Terry MAY overrule it.

- **The admins' alert of 2026-12-13 was decided and never delivered.** The notifier's log showed
  the 10:00 UTC run deciding the throwaway search `started_failing`, claiming the admins' day and
  failing its one send; the admins' day item held SES's error, `MessageRejected: Email address is
  not verified`, with the address hidden (D92). Terry's account held two verified addresses, each
  `SUCCESS`, but **the address his user item holds, the one his Google sign-in gives in lowercase,
  was not one of them as written**: his verified address has capitals. He verified the lowercase
  form at about 3:00pm EST, and it printed `true`.
- **Every address ItineraryWatch emails MUST be verified exactly as it stores it**, which is as
  Clerk gives it at sign-in: the guide's 6.1, which 8.9 follows, MUST say so, and that a Google
  sign-in gives it in lowercase.
- **No alert was lost** (D153): a failed send stores no state for its searches, so the next day's
  run decides the throwaway `started_failing` again and sends. **Demo step 6 moves to 2026-12-14**,
  about 5:00 to 5:15am EST and no later than 7:00am, with the subject `ItineraryWatch: 1 search
  alert on 2026-12-14`.
- **Until then the cause is likely, not proved**: the 2026-12-14 alert arriving proves it.
- **Terry, 2026-12-13: "Yes, card it in Backlog"**: ItineraryWatch SHOULD lower-case every
  address it stores or sends to, and every address verified in SES SHOULD be the lower-case form.
  It is card #103, built only once the 2026-12-14 alert proves the cause.

## D165: How v0.10 settles what Clerk can set up: the architect researches it before the epic

**Terry, 2026-12-13 at about 3:35pm EST**, on the first of v0.10's questions
([docs/handoff-v0.9-to-v0.10.md](handoff-v0.9-to-v0.10.md), "What to do first"): "Whatever you
prefer, as long as the work gets done." The architect chose to research it before proposing the
epic, in place of a research story as the epic's first turn. Terry added: "Clerk has a CLI and MCP
and both should be installed on this laptop".

- **The architect settles how much of a Clerk production instance an owner's own Clerk credential
  can set up before it proposes `docs/epics/v0.10.md`**, so that the epic's Clerk stories are
  designed, not left open, and no turn waits on a research turn.
- **The research reads Clerk's public documentation only**, its Backend API, its Platform API, its
  CLI and its MCP server, through a subagent of the architect's, and is recorded in
  `docs/research/clerk-setup.md`. **No agent MAY sign in to Clerk, call its API, or install or run
  its CLI or MCP server** (D116): the command runs on the owner's computer with the owner's own
  Clerk sign-in, and Terry proves any real call.
- **Terry's laptop already holds Clerk's CLI and MCP server.** That is evidence the command MAY call
  the CLI with the owner's own sign-in, as it calls `aws` and `gh`; it gives no agent leave to use
  them (D116).
- **The research's answer**, in `docs/research/clerk-setup.md`: **every Clerk step of the guide but
  the Account Portal's redirect fallbacks can be done through Clerk's Platform API**, which its CLI
  calls with the owner's `clerk auth login`; three of the four Clerk values need no credential; and
  Clerk's DNS records can be read by API and written into Cloudflare. **The Platform API is in
  private beta**, and six points the documentation does not settle are for Terry to prove on his own
  computer before a story depends on them.

## D166: The setup command is Python under `infra/`, run with `uv` on the owner's computer

**Terry, 2026-12-13 at about 3:40pm EST**, on v0.10's second question: "Python with uv", the
architect's recommendation.

- **v0.10's setup command MUST be Python, in `infra/`, run with `uv run`**, so that it reuses the
  CDK app and its checks of the instance's values (`instance_from_environment`) rather than copying
  them, and runs the same in PowerShell 7 and bash.
- **It runs on the owner's own computer**, since the AWS bootstrap needs the owner's administrator
  credentials and `clerk auth login` needs their browser (D161, D165). **It calls `aws`, `gh`, the
  pinned CDK CLI and `clerk` with the sign-ins the owner already holds.**
- **Not chosen**: a Rust binary, which D38's order would favour, since it would copy the value
  checks out of Python and need a build for each operating system while mostly calling other
  commands; and splitting the work with GitHub Actions, which would widen the scoped policies (D47,
  D150) and leave two places to watch.

## D167: The command takes its values as flags, a JSON file or both, with help at every level

**Terry, 2026-12-13 at about 3:45pm EST**, on v0.10's third question, the values file's shape:
"Kind of thinking either use awscli style cmdline args with multi depth help OR a specified JSON
file, so it's both human and agent friendly." The architect proposed the shape below, after AWS's
CLI, and Terry answered "Yes, that shape".

- **One command, `uv run itinerarywatch`, with subcommands** `setup`, `status`, `teardown` and
  `values`, **and `--help` at every level**. `setup` runs its stages (`aws`, `github`,
  `cloudflare`, `clerk`, `ses`, `deploy`) in order, or one named stage alone, each with its own
  help. **Every stage MUST be idempotent**, so that a stopped run is simply run again.
- **The owner's values are few**: `domain`, `admin_email` and `aws_region` are required; the check
  time, the sender's name, the API's subdomain and the bootstrap qualifier are optional, with
  defaults. **No default MAY be Terry's own value** (D147, 6), so the region has none. **The
  command derives every other key of `ITINERARYWATCH_INSTANCE`**, whose 17 keys and checks stay as
  they are, so `deploy.yml` and the CDK app do not change for it, **and sets the variable once**,
  after everything it derives is known.
- **Values come from flags, from a file, or both**: `--values <file>` reads a JSON file whose keys
  are the flags' names in snake case (`--admin-email` is `admin_email`), as AWS's
  `--cli-input-json`; `values --skeleton` prints one with every key, the defaults filled in and the
  required ones marked, as `--generate-cli-skeleton`; **a flag overrides the same key in the
  file**.
- **The owner's file's keys MUST be snake case** (Terry, a few minutes later: "go snake case in
  the JSON though. admin-email becomes admin_email in JSON"), in place of the camel case first
  proposed. **`ITINERARYWATCH_INSTANCE` keeps its camel-case keys**, since the deploy, the CDK app
  and the web build read them and no owner edits that variable.
- **A run given its values by flags MUST save the resolved values to a file**, outside the clone,
  which every later run and the teardown read, so that what an instance was set up with is
  recorded.
- **For agents and scripts**: `--output json` answers in JSON, with stable exit codes, and
  `--dry-run` prints the plan and changes nothing. **When the command waits on the owner**, such as
  SES's verification link or `clerk auth login`, it MUST say which step, and exit with a code of its
  own rather than hang.
- **"Agent-friendly" means an agent MAY write the values, read the help and read the output.
  Running it against an instance stays the owner's**, with the owner's own sign-ins (D116); letting
  an agent run it would be a change to D116, for Terry alone.

## D168: Where the command's credentials come from

**Terry, 2026-12-13 at about 3:55pm EST**, on v0.10's fourth question: "Create-tokens token", the
architect's recommendation for Cloudflare. The rest is as the architect put it with the question.

- **No credential MAY be passed as a flag, written into the values file, or reach an agent** (D43,
  D45, D116): a flag lands in the shell's history, and the file is saved for later runs.
- **AWS: the owner's own profile**, from `--aws-profile` or `AWS_PROFILE`. **The first run records
  the account's id in the saved values file**, which is never committed (D92), **and every later
  run, the teardown included, MUST refuse to act as any other account.** The first run MUST refuse
  an account that already holds another instance's resources, since every instance's are named
  alike (D160).
- **GitHub: the owner's `gh auth login`**, its scopes checked before anything is made.
- **Clerk: the owner's `clerk auth login`**, kept in the operating system's keyring by Clerk's CLI
  (D165); the command never reads Clerk's secret key.
- **(Replaced by D220 from E0.11-T01-S01: an account-owned token.)** **Cloudflare: one token the
  owner makes by hand from the dashboard's "Create additional tokens" template**, given to the
  command at a hidden prompt or in an environment variable, and held in memory only. **The command
  mints with it the narrow tokens it needs**, each limited to the instance's zone or account and to
  named permissions: its own token for the DNS records, and the deploy's DNS and Workers tokens
  (`setup.md` 4.3 and 4.4), **which go straight into the fork's secrets, so that no token's value
  is ever shown or pasted.** The Workers token keeps the Legacy "Workers Scripts" permission until
  card #100 proves the newer one.
- **The owner MUST delete the "Create additional tokens" token once the run is done, and the command
  MUST say so**: Cloudflare warns that it "can create tokens with access to any of a user's
  resources" (its "Create tokens via the API" page, read 2026-12-13).
- **Not chosen**: the owner making the two deploy tokens by hand, as today, which keeps any
  stronger token from existing but keeps the walk's token steps, whose pages and labels caused
  three of its gaps.

## D169: Which Backlog cards join v0.10

**Terry, 2026-12-13 at about 3:58pm EST**, on v0.10's fifth question: "Yes, as proposed".

- **Card #101 joins** (D162): the one-command teardown needs `itinerarywatch-cfn-exec-2` to allow
  `lambda:GetEventSourceMapping` on `*` in the instance's region.
- **Card #103 joins** (D164), **built only once the 2026-12-14 alert proves its cause**: the
  command's SES step verifies `admin_email` in lower case, by the rule #103 sets.
- **Card #102 joins** (D158 (b), D163): the six workflow messages MUST point at the command, not at
  `infra/README.md`'s bootstrap step.
- **A new card joins: the web app's Worker name becomes an optional value**, whose default stays
  `itinerarywatch-web`, so that Terry's instance does not change, and so that one Cloudflare
  account MAY hold more than one instance. **The command MUST refuse to deploy over a Worker of
  that name that is not its own instance's.** `setup.md` 1.3's rule of one instance a Cloudflare
  account is relaxed only once this card is merged.
- **Card #100 stays in Backlog**: the command mints the Workers token with the proved Legacy
  permission (D168).

## D170: v0.10 is proved by a throwaway walk that reuses Terry's Cloudflare account and Clerk workspace

**Terry, 2026-12-13 at about 3:59pm EST**, on v0.10's sixth question: "Throwaway, reuse accounts",
the architect's recommendation.

- **Before any Clerk story is built, Terry runs `clerk config schema --instance prod` on his own
  computer** against an application of his, which changes nothing and prints no secret, and gives
  the architect its output. It settles three of the six points `docs/research/clerk-setup.md`
  leaves open: the sign-in methods' fields, the sign-up mode's key, and whether the Account
  Portal's redirect fallbacks are in the config.
- **The walk sets up a throwaway instance with the command, then tears it down with it**, Terry
  running every step on his own computer with his own sign-ins (D116):
  - **New**: an AWS member account in his Organization, since one account holds one instance
    (D147, 6); a fork; and a Clerk application in his existing workspace.
  - **Reused**: his throwaway domain, added back as a zone in his existing Cloudflare account,
    under a Worker name of its own (D169).
- **It passes when** the deploy is green, Terry signs in with a password and is an admin from his
  first sign-in, a watch is checked at once, and the first scheduled check runs, as v0.9's part 2;
  **and `teardown` removes everything the setup made, as one command.**
- **The targets: under 30 minutes of Terry's active time for the setup, and under 10 for the
  teardown**, with the command, not Terry, waiting on DNS, the certificates and Clerk. Time he
  spends waiting on the outside world with nothing to do is not counted as active, and the record
  says how much there was.
- **Not proved by it**: invite-only on Clerk's Hobby plan, since the workspace is on a paid plan
  (D163); and a stranger's path through making new accounts, which stays by hand (D161).
- **Not chosen**: every account new, as in v0.9; and a `--dry-run` against Terry's own instance.

## D171: Setup in one command is best effort, and MUST work for Terry's own accounts

**Terry, 2026-12-13 at about 4:00pm EST**, while the architect drafted v0.10: "We are just going
for best effort on install. It needs to work _for me_ with _my accounts_. If someone forks and
default accounts don't have what they need, that's work they need to figure out".

- **v0.10's command MUST work with Terry's accounts**: his AWS Organization and its member
  accounts, his Cloudflare account, his Clerk workspace on its paid plan, and his GitHub account.
  The walk (D170) proves exactly that.
- **No story MAY add a fallback, a workaround or a branch for an account that lacks what Terry's
  have**, such as Clerk's Hobby plan without invite-only, a workspace without the Platform API, or a
  standalone AWS account. **Where a provider refuses for want of a plan, a quota or an access, the
  command MUST stop with the provider's own words and the step it was on**, and that is all.
- **The command still MUST NOT harm what it was not pointed at**: the account guard and the refusal
  of an account or a Worker that holds another instance (D168, D169) stay, since they protect
  Terry's own instance.
- **`docs/setup.md` MUST say that the command is proved on Terry's accounts only**, and that a fork
  whose accounts differ MAY need work of its own. **This narrows D147, 7's "a stranger can set up
  an instance from `docs/setup.md` alone"** for v0.10's command.

## D172: Epic v0.10's stories, proposed

**The architect, 2026-12-13**, after D165 to D171.

- **v0.10's description is in [docs/epics/v0.10.md](epics/v0.10.md)**: twelve stories in four
  turns, with its plan block, proposed and awaiting Terry's approval. **`docs/roadmap.md` gains
  v0.10 between v0.9 and v1.0**, as D161 makes it the next epic.
- **The architect's design calls in it**, within D165 to D171, each of which Terry MAY overrule; the
  epic gives them in full:
  - **The command is the package `itinerarywatch_setup` in `infra/`**, entry `itinerarywatch`, and
    the owner's values are three required keys and five optional ones with generic defaults.
  - **Seven stages in order**, `check`, `cloudflare`, `aws`, `github`, `clerk`, `ses` and
    `deploy`, with exit codes of their own for waiting on the world and on the owner.
  - **The resolved values are saved at `~/.itinerarywatch/<domain>.json`**, with the account's id
    and what each stage made, never a secret.
  - **`deploy.yml` gains `workflow_dispatch` on `main`**, so that the command deploys without a
    commit.
  - **Clerk's invitation carries `{"admin": true}`**, so that the first user is an admin from
    sign-up.
  - **The Worker's name is the optional key `webWorkerName`**, absent in Terry's variable.
  - **`teardown` leaves the fork and the member account by hand**, and deletes the data table only
    when it is empty or `--delete-data` is given.
  - **The old guide moves to `docs/setup-by-hand.md`** until the walk proves the command.
- **Its milestone cap would be 19.75 hours** (D107). **No turn starts until Terry approves it**
  (D18, D42); its turns SHOULD wait for v0.9's acceptance unless Terry says otherwise.

## D173: Epic v0.10 is approved, and T01 starts before v0.9's acceptance

**Terry, 2026-12-13 at about 4:05pm EST**: "approved. Write it up and have an EC2 dev lead work".
This approves [docs/epics/v0.10.md](epics/v0.10.md) and its plan block as D172 proposed them, with
every design call in it.

- **T01 starts now**, before v0.9's acceptance, on Terry's word, in place of the epic's "SHOULD wait
  for v0.9's acceptance". **v0.9 stays open** until its demo step 6 on 2026-12-14 and Terry's word
  (D164); its epic card #31 stays In Progress beside v0.10's.
- **E0.10-T01-S04 (#103) still waits on the 2026-12-14 alert proving D164's cause**, so T01 builds
  S01 to S03 now, and S04 joins T01, or moves to T02, once the alert is in.
- **v0.10's epic card MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its twelve stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.10` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 19.75 hours (D107): the architect adds it to `scripts/milestones.json` once the
  keeper gives the cards' numbers.
- **T01's dev lead starts once the keeper has made T01's plan lease** and given its "GO-AHEAD"; its
  milestone is added, and its cards move to In Progress, only once it is running and its model and
  effort are checked (D82, D94).

## D174: v0.9 is accepted

**Terry, 2026-12-13 at about 4:10pm EST**: "0.9 is all approved and moved to completed". He moved
v0.9's epic card #31 and its story cards #89 to #99 to Completed himself.

- **v0.9 is accepted before its demo step 6**, on Terry's word, as v0.7 was before its step f
  (D123). **The `v0.9` milestone is removed from `scripts/milestones.json`** in this change, and the
  keeper then stops it (D84, rule 3).
- **Step 6 still runs on 2026-12-14**, as D164 has it: the admins' alert is expected about 5:00 to
  5:15am EST, the throwaway watch `5f96c854` is then removed, and the outcome is added to step 6 of
  `docs/runs/v0.9-owner-and-self-hosting.md`. **Its arrival is also what E0.10-T01-S04 (#103) waits
  on** (D173).

## D175: E0.10-T01-S01's four calls on the command's frame

**The architect, 2026-12-13 at about 4:35pm EST**, accepting the T01 dev lead's four
recommendations for E0.10-T01-S01, with two additions to the fourth. Terry MAY overrule any of
them.

1. **The Cloudflare token (D168) is read from `ITINERARYWATCH_CLOUDFLARE_TOKEN`, else from a hidden
   prompt**, never `CLOUDFLARE_API_TOKEN`, which names the deploy's narrow DNS secret.
2. **AWS is called through boto3**, not the `aws` CLI, in place of D166's "calls `aws`": boto3 reads
   the same profile and is tested with botocore's Stubber. **S01 adds, pinned, boto3 with its type
   stubs, httpx for Cloudflare's API (its `MockTransport` the fake) and cryptography for the
   JWK-to-PEM conversion.** `gh`, `clerk` and the pinned CDK CLI stay subprocesses.
3. **`check` runs the frame's tool checks, then each stage's own read-only check**, so that each T02
   story adds its stage's checks without a shared list. **A stage not yet built stops with exit 1**,
   naming its story, since codes 2 to 6 (D172) do not fit it.
4. **A value comes from a flag, else the `--values` file, else the saved file, else its default**;
   `admin_email` is lower-cased (D164). The owner's values are checked by deriving the 17 keys, with
   placeholders for the derived ones, and running `parse_instance`, the function
   `instance_from_environment` wraps, with an error reported under the owner's snake-case key; no
   check is copied (D167). **The architect's additions:**
   - **The domain MUST come from a flag or `--values`**, since it names the saved file; with
     neither, the command exits 2 and lists the saved files.
   - **A run whose value differs from the saved file's, for a key a finished stage already used,
     MUST stop with exit 3 and name the key**, and never change it quietly: at least `domain`,
     `aws_region`, `bootstrap_qualifier`, `api_subdomain` and `web_worker_name`. Changing one is a
     teardown and a new setup.

## D176: What E0.10-T01-S01 settled

**The architect, 2026-12-13**, accepting the T01 dev lead's calls in PR #111 (E0.10-T01-S01, the
command's frame, merged as 59f1b28 and deployed green), within D167, D172 and D175. Terry MAY
overrule any of them.

- **`infra/` is now an installed project**, built with `uv_build`, holding `itinerarywatch_infra`
  and `itinerarywatch_setup`, so that the `itinerarywatch` script imports both; `[tool.uv] package
  = false` is gone. The CDK app, `app.py`, stays outside the wheel. The deploy and `cdk synth` were
  proved unchanged by the merge's own deploy.
- **`python-dateutil` drops to 2.9.0.post0 and `tzdata` leaves the lock**, since botocore requires
  `python-dateutil<3`; nothing in `infra/` or `scripts/` imports either.
- **Each stage and teardown step is found by name**, `stage_<name>.py` exposing `STAGE` and
  `teardown_<name>.py` exposing `STEP`, so that each T02 story adds a module and edits no shared
  file; a stage not yet built exits 1, naming its story (D175, 3).
- **A child process gets an empty standard input** and never the Cloudflare token's variable, and on
  Windows a `.cmd` or `.bat` tool is refused an argument `cmd.exe` would read. **So JSON goes on
  standard input or in a file, and a CDK CLI call MUST NOT wait for an answer** (`--require-approval
  never` for the deploy-role stack, E0.10-T02-S01).
- **`--dry-run` calls neither a stage's check nor its run**, so it makes no provider call; an agent
  MAY run it.
- **The values are saved after the locked-key check (D175) and before `check` runs**; a stage's
  record is saved even when it stops part-way, and a stage is finished only once its run returns.
- **A refusal of `parse_instance` is matched to the owner's key by its wording**, pinned by a test
  for every key.
- **Left for later**: moving `config.py`'s import of `aws_cdk` into `environment()`, which would
  spare the command jsii's start-up; and **E0.10-T03-S02 MUST clear the stages' records on a
  teardown**, or a new setup with another region would be refused.

## D177: What E0.10-T01-S03 settled

**The architect, 2026-12-13**, accepting the T01 dev lead's calls in PR #110 (E0.10-T01-S03, a
configurable Worker name, card #106, merged as 0066980), within D169. Terry MAY overrule any of
them.

- **`webWorkerName` is the one optional key of `ITINERARYWATCH_INSTANCE`**: absent, the Worker is
  `itinerarywatch-web`, so that Terry's variable, which has no such key, builds a byte-identical
  Wrangler configuration; **`null` is refused**, since absence is what means the default.
- **A Worker's name is 1 to 63 lowercase letters, digits and hyphens, with no hyphen at either
  end**, narrower than Cloudflare allows, so that it stays a DNS label whatever `workers_dev` is
  set to; `infra/` and `web/` check it alike.
- **`instance.example.json` holds no `webWorkerName`**, so that CI builds the path Terry's variable
  takes; a test proves the example with the key passes on both sides. This departs from the
  epic's row for E0.10-T01-S03, which listed that file.
- **The command always writes `webWorkerName`**, from the owner's `web_worker_name`, so that an
  instance it sets up names its Worker even when it is the default, and config's check is the only
  one (D167).
- **The name is kept out of the web bundle**; only the generated Wrangler configuration holds it.

## D178: T01 ends; S04 moves to T02, which starts tonight

**Terry, 2026-12-13 at 6:20pm EST: "Yes, start T02 tonight"**, to the architect's question whether
to end T01 and start T02; and "archive T01 dev lead when ready".

- **T01 ends with S01, S02 and S03 merged** (PRs #111, #109 and #110; D176, D177), their cards
  #105, #101 and #106 in Ready For Review. Terry deleted `itinerarywatch-cfn-exec-2`'s v1 before
  #109 merged and applied v6 after it. T01's dev lead is archived and `v0.10-T01` is removed from
  `scripts/milestones.json`.
- **E0.10-T01-S04 (card #103) moves to T02**, as the epic says it does when v0.9's step 6 has not
  proved D164's cause by T01's end. It keeps its name and its plan entry (a Sonnet implementer and
  an Opus reviewer), and **MUST NOT start until the architect tells T02's dev lead that the
  2026-12-14 alert has proved that cause**.
- **E0.10-T02-S04, the `clerk` stage (card #110), MUST NOT start until the architect has given
  T02's dev lead Terry's `clerk --version` and `clerk config schema --instance prod` output** (the
  epic's "What Terry provides"). The other three T02 stories start at once.

## D179: T02's five calls on the stages

**The architect, 2026-12-13**, answering the T02 dev lead's five calls that the epic does not
settle. Terry MAY overrule any of them.

1. **The fork is read before the `aws` stage needs it.** The deploy-role stack's trust is made of
   the three GitHub keys, and `aws` runs before `github`, so **E0.10-T02-S01 adds
   `infra/itinerarywatch_setup/fork.py`**, `read_fork(context) -> Fork(full_name, owner_id,
   repository_id)`: `origin` through the runner, then `gh api repos/<owner>/<name>`, **refusing with
   exit 3 a repository that is not a fork or is `SixbucksSolutions/ItineraryWatch`**, so that no role
   the command makes trusts the upstream. The `aws` stage gives the CDK CLI the fork's real keys
   and placeholders for the rest, as `docs/setup.md` 2.1 does. **E0.10-T02-S03 reuses `fork.py`**:
   it MAY be built at once against that signature, and merges after S01.
2. **Every Cloudflare token the command mints is named for its domain**: `itinerarywatch-dns
   <domain>`, `itinerarywatch-workers <domain>` and `itinerarywatch-setup <domain>`, never the bare
   names `docs/setup.md` 4.3 and 4.4 give, which Terry's own instance's tokens hold in the account
   the walk reuses (D170; **D216 corrects this**). **A token found by its name is never minted
   again**; one whose secret the saved record does not mark as set has its value rolled and is then
   set. **The command MUST NOT change or delete a token whose name is not one of its own domain's.**
3. **The command's own DNS token is minted by the DNS writer at its first use**, in any stage and
   any process, with `expires_on` two hours ahead, scoped to the zone with DNS Write, after
   deleting this domain's earlier `itinerarywatch-setup <domain>` tokens. It is held in memory only.
4. **A record the command did not write whose content is already exactly what is wanted is left as
   it is**, its id returned and never recorded as the command's, so that teardown never deletes it.
   A record of that name with other content, or a CNAME clash with another type, is refused with
   exit 3, naming it.
5. **A Worker of `web_worker_name` is this instance's** when it does not exist yet, or when the
   account's Workers custom domains hold the instance's `domain` with that Worker as its service,
   or when the saved record says this instance deployed it (E0.10-T03-S01 writes that record), so
   that a run stopped half-way can run again. Any other is refused with exit 3, naming the Worker and
   the domain it serves.

**And the dev lead's calls within the epic stand, with one rule added: "the account holds another
instance" MUST NOT be true of the instance's own resources on a run again.** A policy, a stack or
the table that exists is another instance's only when the saved record does not hold this
account's id; the guard reads the record first.

## D180: Terry's Clerk schema; the `clerk` stage starts

**Terry, 2026-12-13 at about 6:45pm EST**, ran the Clerk CLI 4.7.1 on his computer, signed in, and
gave the architect `clerk config schema --instance prod`'s output for his application, as the
epic's "What Terry provides" asks for E0.10-T02-S04 (D178). It holds no value of his.
`docs/research/clerk-setup.md`'s "What Terry's schema settled" records what it shows.

- **The configuration the `clerk` stage patches holds exactly these keys**:
  `auth_access_control.sign_up_mode` set to `restricted`, and the `auth_email` and `auth_password`
  fields the research note lists. **It MUST NOT patch a key the schema does not hold.**
- **The redirect fallbacks are not in the configuration**, so they stay the owner's step, which the
  command prints with the values to set (the epic's "else the owner's step").
- **Every `clerk` call passes `--app`** and runs with `CLERK_TELEMETRY_DISABLED=1`; the command
  never runs `clerk link`.
- **E0.10-T02-S04 (card #110) starts now.** The schema is on the host at
  `/home/ubuntu/.cache/itinerarywatch-clerk-config-schema-2025-01-01.json`, for its fakes; it is
  Clerk's, and MUST NOT be committed whole.

## D181: Two short-lived Cloudflare tokens, one to look up and one to write DNS

**(From E0.11-T01-S01, D220 makes both tokens, and the owner's, account-owned, and limits the
lookup token to the instance's account.)**

**The architect, 2026-12-13**, answering the T02 dev lead: Cloudflare's "Create additional tokens"
template grants only "API Tokens Write" (User), so the owner's token cannot read a zone, an account
or a Worker, and D179 (3)'s zone-scoped token cannot be minted before the zone's id is known.
Terry MAY overrule it.

- **The command's first Cloudflare call, in any stage, `check` included, mints a lookup token,
  `itinerarywatch-lookup <domain>`**: Zone Read on every zone, and Account Settings Read and
  Workers Scripts Read on every account, of the owner's; it expires 15 minutes ahead, only reads,
  is held in memory only, and is minted after this domain's earlier lookup tokens are deleted. It
  finds the zone by name, its account, and the Workers and their custom domains.
- **Then, once the zone is known, the DNS writer mints `itinerarywatch-setup <domain>` as D179 (3)
  says**: DNS Write on that zone only, two hours ahead. **No token the command mints MAY write
  anything but the instance's own zone**, and the deploy's two tokens stay as D179 (2) names them.
- **Minting the lookup token is the one change `check` makes**, to tokens only and never to the
  instance's resources. **`--dry-run` MUST NOT mint one**: it calls no provider (D176).
- **`teardown` deletes this domain's lookup and setup tokens** with the instance's other tokens,
  and the owner deletes the create-tokens token after the run, as D168 says.

## D182: Clerk's CLI is pinned and run through `npx`

**The architect, 2026-12-13**, answering the T02 dev lead for E0.10-T02-S04. Terry MAY overrule it.

- **The command runs Clerk's CLI as `npx --yes clerk@<CLERK_CLI_VERSION>`**, a constant beside
  `CDK_CLI_VERSION`, set to `4.7.1`, the version Terry's schema came from (D180), as the CDK's CLI
  is pinned. **`clerk` leaves the tools `check` looks for**: `npx` comes with `node`. A change of
  the version MUST come with the schema checked again.
- **The owner signs in with the same pin**, `npx --yes clerk@4.7.1 auth login`, and the command's
  help and refusals MUST name that form. The sign-in is kept in the operating system's keyring,
  so it holds across runs.
- **E0.10-T02-S04 edits the frame's `providers.py` and `stages.py`**, names them in its PR as shared
  files, and merges after S02 and S03.

## D183: The `clerk` stage's patch, in full

**The architect, 2026-12-13**, correcting D180's list, which left out the session token's claims
that the epic's stage 5 needs; raised by the T02 dev lead. Terry MAY overrule it. **The `clerk`
stage patches exactly these, and leaves every other key at what the instance holds**:

- **`session.claims`**, which the schema holds as an object, set to exactly
  `{"email": "{{user.primary_email_address}}", "admin": "{{user.public_metadata.admin}}"}`, as
  `docs/setup.md` 5.5 has it (D106, D150, D154); `session.lifetime` and
  `session.allowed_clock_skew` are not patched.
- **`auth_access_control.sign_up_mode`**: `restricted` (D180).
- **`auth_email`**: `used_for_sign_up`, `used_for_sign_in`, `required_for_sign_up` and
  `verify_at_sign_up` true, and `verification_strategies` `["email_code"]`, as `docs/setup.md` 5.2
  has it. `sign_in_strategies` is not patched: the sign-in is by password, not by an email code
  or link.
- **`auth_password`**: `enabled` and `required` true; every other field, `device_trust` included,
  is left as it is.

## D184: The `clerk` stage's DMARC, waits, order and ids

**The architect, 2026-12-13**, answering the T02 dev lead on E0.10-T02-S04's review. Terry MAY
overrule it.

1. **`_dmarc` is written only when the zone has none.** Clerk requires a DMARC policy and accepts
   any valid one, and its domains list gives that record no `automation_disposition`. So the stage
   reads the zone's `_dmarc` TXT records through the DNS writer: **one that starts `v=DMARC1` is
   left as it is**; with none, the stage writes Clerk's value, marked as the command's, so that
   teardown removes it; any other `_dmarc` TXT stops the run with exit 5, naming it. **E0.10-T03-S01's
   `ses` stage uses the same rule and the same helper**, which the DNS writer exposes as a read.
2. **The stage waits until Clerk's overall `status` is `complete`**, and until `mail.status` is
   `complete` whenever `mail.required` is true, besides DNS and the certificates: the invitation
   and the email code at sign-up need mail verified.
3. **The configuration is patched as soon as the instance is found or made**, before any wait, so
   that a run stopped by a wait never leaves an instance whose sign-up is still public.
4. **No Clerk id is printed, on the owner's terminal or anywhere** (D92): a refusal describes an
   application by its name and creation time. **`npm notice` lines are dropped from every refusal
   of a tool run through `npx`**, the CDK's CLI included, since they echo the whole command line.

**Clerk's answer to creating an instance carries the production secret key**, and `clerk api`
cannot ask for it to be left out. The command drops it when it parses the answer and never
prints, records or echoes it; it passes through memory only, which D168 allows.

## D185: What E0.10-T02-S01 settled

**The architect, 2026-12-13**, accepting the T02 dev lead's calls in PR #113 (E0.10-T02-S01, the
`aws` stage, card #107, merged as 51cf7fc), within D179 and D184. Terry MAY overrule any of them.

- **The CDK CLI acts only as the profile's account**: with a profile, `--profile` goes on every call
  beside `AWS_PROFILE`, so that exported keys cannot redirect it, and **a `DeployRoleArn` in another
  account, read back or printed by the CLI, is refused with exit 3** before anything is recorded.
- **The account is recorded just before the first write**, after the fork is read, so that a run
  refused earlier leaves no account saved.
- **The API's certificate is requested with an idempotency token** from the SHA-256 of the API
  domain, and, for a replacement, of the domain and the forgotten certificate's ARN, so that a
  replacement never waits out ACM's hour. A forgotten certificate is named for the owner to delete.
- **The Lambda limit's check in the `aws` stage's `check` blocks every `setup`**, as the epic says.
- **`status --dry-run` reads the saved file only and calls no stage's `state()`** (D176): each stage
  is reported unknown, with its record's keys and never their values; a test runs every dry-run
  command against providers that all fail.
- **`fork.py` drops any user-info from `origin` before it names it**, so that a token in a remote
  URL is never printed.
- **Left for the walk**: whether `cdk bootstrap` asks a question under the command.

## D186: What E0.10-T02-S02 settled

**The architect, 2026-12-13**, accepting the T02 dev lead's calls in PR #114 (E0.10-T02-S02, the
`cloudflare` stage and the DNS writer, card #108, merged as 49c36cc), within D179 and D181. Terry
MAY overrule any of them.

- **Every record the DNS writer writes carries the comment `itinerarywatch <domain>`**, and it
  writes only A, AAAA, CNAME, OPENPGPKEY, PTR and TXT records, refusing any other type before
  anything is sent: an MX needs a priority its interface cannot carry, and an NS a check it does
  not make.
- **A proxied record that is not the command's is refused.**
- **A token is minted again when it has under 60 seconds left**, the old one deleted first; **a
  deploy token that is not active is deleted and minted anew**, then set, never rolled, since
  Cloudflare does not say whether a roll makes a disabled token active.
- **A token name over Cloudflare's 120 characters is refused with exit 3**, before anything is sent.
- **The `deploy` stage records `web_worker_deployed`**, which the Worker's guard reads (D179, 5).
- **Two runs for one domain at once can delete each other's short-lived tokens**; the one refused
  stops with exit 6, and running it again mints anew.
- **`cloudflare_tokens.delete_tokens_named` and `own_token_names` are for E0.10-T03-S02**, which
  MUST delete this domain's lookup, setup and deploy tokens (D181).
- **A story's command test keeps only its own stage** (`hide_other_stages` in `tests/setup_rig.py`),
  so that a merged stage's real check never runs in another's test.

## D187: What E0.10-T02-S03 settled

**The architect, 2026-12-13**, accepting the T02 dev lead's calls in PR #112 (E0.10-T02-S03, the
`github` stage, card #109), within D179. Terry MAY overrule any of them.

- **The stage reads the account and the deploy role the `aws` stage recorded first**, and stops
  before any GitHub call when either is missing; it makes no account guard of its own.
- **`gh` needs the `repo` scope only**: the stage writes no workflow file.
- **The two AWS values are repository secrets, set on standard input** (D92, D168), again only when
  the saved record does not say they were set to the same values or GitHub no longer has them.
  **The instance's variable is left to E0.10-T03-S01's `deploy` stage**, which sets it once with
  this module's `set_instance_variable`.
- **The OIDC subject counts as set only when `use_default` and `use_immutable_subject` are both
  true**, and a role trust with no `sub` condition is refused with exit 3.
- **Only workflows GitHub switched off as a fork's (`disabled_fork`) are switched on, and
  `deploy.yml` in any `disabled_*` state**; one the owner switched off stays off. **A missing
  `deploy.yml` waits on the owner, exit 5**, before any workflow is switched on.
- **Left for the walk**: whether switching on a `disabled_fork` workflow through the API works, and
  `gh api`'s words for a missing secret.

## D188: What E0.10-T02-S04 settled

**The architect, 2026-12-13**, accepting the T02 dev lead's calls in PR #115 (E0.10-T02-S04, the
`clerk` stage, card #110), within D180 and D182 to D184. Terry MAY overrule any of them.

- **Every call is `npx --yes clerk@4.7.1 --mode agent`**, with `--app` on every call but the
  application's listing and creation; **the sign-in's check is the application's listing**, and
  only a 401 or `auth_required` counts as signed out (exit 5, naming the pinned `auth login`); a
  403 stays exit 6.
- **The application is the recorded one, else the one named `ItineraryWatch <domain>`, else a new
  one**; two or more of that name stop with exit 3, each described by its instances' environment
  types, since Clerk gives no creation time, and the owner told to rename all but one (D184, 4).
  A recorded application that is gone is exit 3.
- **The production instance is made without cloning**, and a 409 means it is read again.
- **The configuration is patched leaf by leaf, only where it differs, and read back**; with session
  claims beyond D183's two, the other leaves are patched first, so that sign-up is invite-only, and
  the run then waits on the owner (exit 5), naming the extra claims' keys only.
- **A CNAME Clerk lists with no `automation_disposition` is written**, through the DNS writer, which
  never changes a record that is not the command's. A missing or empty `dns_targets` is exit 4.
- **Two `v=DMARC1` policies in the zone stop the run with exit 5** (RFC 7489, 6.6.3).
- **The wait** reads every 15 seconds for up to 20 minutes; certificates still `not_started` 5
  minutes after DNS completes send the owner to the dashboard's "Deploy certificates" (exit 5).
- **A JWKS that is not a 200 is exit 4; a malformed one is exit 6.**
- **Left for the walk**: whether `config patch` deep-merges and reads standard input with no
  terminal, whether `dns_targets` carries a disposition, whether the Platform API's calls work
  without the private beta, what a production instance made without cloning holds, and whether the
  certificates start by themselves.

## D189: T02 ends; S04 moves to T03, which starts tonight

**Terry, 2026-12-13 at about 8:15pm EST: "if T02 is done, archive its dev lead and start next piece
of work"**, which is T03.

- **T02 ends with its four stages merged and deployed** (PRs #113, #114, #112 and #115; D185 to
  D188), their cards #107 to #110 in Ready For Review. T02's dev lead is archived and `v0.10-T02`
  is removed from `scripts/milestones.json`.
- **E0.10-T01-S04 (card #103) moves to T03**, keeping its name and plan entry (D178), and **MUST NOT
  start until the architect tells T03's dev lead that the 2026-12-14 alert has proved D164's
  cause**.
- **T03's three stories start at once**, E0.10-T03-S03 only after S01 and S02 are merged, as the
  epic's merge order says.

## D190: Teardown's Worker, account and address

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S02. Terry MAY overrule it.

1. **Teardown deletes the Worker with the deploy's own `itinerarywatch-workers <domain>` token**
   (D179, 2): it rolls the token, holds the value in memory only, deletes the Worker, and the tokens'
   step then deletes the token. If the token is gone and the Worker is not, the token is minted anew
   exactly as the `cloudflare` stage mints it. **The Worker is deleted only when D179 (5) says it is
   this instance's, and never with `force`.** D181's rule that no token the command mints writes
   beyond the zone stands for the lookup and setup tokens; the deploy's two were always the
   exception.
2. **A complete teardown keeps the saved file's AWS account id**, so that a teardown run again is a
   guarded no-op; each stage's record is still removed once that stage is undone (D176). **Setting
   the same domain up in another account is refused until the owner moves the saved file aside**,
   and teardown's last line says so.
3. **The `ses` stage records the address identity it created**, lower-cased, as `address_identity`
   in the owner's saved file, beside `address_identity_created`, and **teardown deletes exactly that
   one**; with the flag and no recorded address, it falls back to `admin_email`. An identity the
   command did not make is never deleted.

**The data table is deleted only when it holds no item or `--delete-data` is given**, as the epic
says (corrected the same evening: this line first misquoted the epic as "only under
`--delete-data`"). **A table that holds items, without the flag, is left as it is, its deletion
protection included; teardown carries on with every other step, and ends with exit 3 naming the
table and the flag**, so that keeping the data never leaves the rest of the instance behind.

## D191: The first admin when the user exists, and the stages' shared names

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S01. Terry MAY overrule it.

1. **When Clerk already has a user with `admin_email`, the `deploy` stage makes that user the
   admin itself**: if the user's `public_metadata.admin` is already `true`, nothing is written;
   otherwise it sets `public_metadata.admin` to `true` through the pinned CLI's `clerk api`, its
   body on standard input, merging with what the metadata holds. **No invitation is sent**, and the
   stage finishes. A pending invitation to that address is not sent again. This is the epic's
   intent, that the owner's admin address is the admin, done without a step left over by hand.
2. **Looking up the user and the invitations, the stage reads each list once, 500 at most, and
   matches the address in code**, so that the address never goes on a command line, where the
   owner's process list would show it (amended the same evening: this first said to ask Clerk for
   the one address, which `clerk api` takes only in its path). **A list that comes back full stops
   the stage with exit 3**, saying the application holds too many to check, rather than missing
   the user.
3. **A name another story uses MUST be public**: `stage_aws.py` and `stage_clerk.py` give public
   names to the account guard and the CLI call that `ses`, `deploy` and `teardown` use, rather than
   those stories reaching for private ones with `noqa: SLF001`. E0.10-T03-S01 adds them, and
   E0.10-T03-S02 merges after it, using them.

## D192: Teardown's log groups, and its one guard

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S02. Terry MAY overrule it.

1. **Teardown deletes the log groups the app stack's resources leave behind** (`docs/setup.md` 9.8),
   after the app stack, so that it removes everything the setup made (D170): only groups named for
   the instance's own resources, `/aws/lambda/itinerarywatch-*` and `itinerarywatch-*` (D46), each
   delete idempotent, through the owner's profile; no policy changes. The setup's account guard
   holds one instance to an account, so those names are this instance's alone.
2. **With no AWS account recorded, teardown refuses whole, with exit 3** (D168), even when the
   `cloudflare` stage minted tokens before the `aws` stage recorded the account; the refusal names
   `docs/setup.md` 9.9's step for the tokens. One guard for all of teardown is simpler, and that
   case arises only when the `aws` stage never reached its first write.

## D193: Where `_dmarc` is written, the variable replaced, and DKIM's failure

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S01's review. Terry MAY
overrule it.

1. **`_dmarc` is written by the `deploy` stage, after SES's DKIM records**, as the epic's stage 7
   has it. **D184 (1) is corrected**: where it says E0.10-T03-S01's `ses` stage uses the rule, it
   means that story's `deploy` stage; `dns.py`'s words are fixed to match.
2. **"Set once" means the variable is written only when GitHub's value differs from the derived
   one, and then replaced**, saying so ("replaced a variable holding other values"), since the
   derived values are the truth and D175's locked keys stop a meaningful change. **A variable whose
   `domain` is another domain is never replaced**: that is another instance's fork, and the stage
   refuses with exit 3, naming both domains. **Nor is one that is not JSON or has no readable
   `domain`**: whose it is cannot be told, so the stage refuses with exit 3 and the owner clears it
   by hand.
3. **SES's DKIM `FAILED` stays exit 6**, and its words name both causes: a record that is wrong or
   proxied, and SES's 72-hour lapse when the records came late. It tells the owner to check that
   the three CNAMEs are DNS only and, for a lapse, to restart verification from SES's console, then
   run again.

## D194: Finding the dispatched deploy

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S01's `deploy` stage, which
records `dispatched_at` before it dispatches `deploy.yml`. Terry MAY overrule it.

1. **A dispatch older than the five-minute window in which its run is looked for, with no run found,
   is treated as never started**, said so, and dispatched anew: GitHub lists a dispatched run
   within seconds, and a second deploy would at worst queue behind the first in `main`'s
   concurrency group. A run is never left waiting for good on a saved file the owner would have to
   edit.
2. **The run is found among `workflow_dispatch` runs on `main` created at or after `dispatched_at`
   less 60 seconds**, an allowance for the owner's clock running ahead of GitHub's. A dispatch of
   someone else's on `main` in that minute would deploy the same code.

## D195: The `api` record's mark, and what is already gone

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S02's review. Terry MAY
overrule it.

1. **`scripts/api_cname.py` writes the command's mark**, the comment `itinerarywatch <domain>`, on
   the `api` CNAME it writes (D116), and adds it on its next run to an existing record of exactly
   the content it wants, so that one rule, D186's, covers every record teardown deletes. **On
   Terry's next deploy his own `api` record gains that comment and nothing else.** It is built in
   E0.10-T03-S02, with tests, and its PR says it changes the deploy's path.
2. **What the owner deleted by hand between runs counts as already undone**: a fork that answers 404
   has no Actions to switch off, and its record is forgotten; a zone that is gone holds no records,
   and the Worker is then found through the recorded `account_id`, or skipped with a line saying so.
   So a teardown run again, `--delete-data` included, reaches every later step.
3. **`status` reports the stages only**, as the epic says; a teardown step's `state()` stays the
   frame's method, unused by `status`.

## D196: A comment the owner wrote, and a Worker with no way in

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S02's re-review. Terry MAY
overrule it.

1. **`scripts/api_cname.py` never replaces a comment it did not write.** An `api` CNAME whose
   content, proxy and TTL are right and which carries no comment gains the mark (D195); one that
   carries a comment of the owner's is left as it is, unmarked, and the deploy says so in a notice,
   so that teardown leaves it and the guide's hand step names it.
2. **When the zone and the deploy's `itinerarywatch-workers <domain>` token are both gone**, the
   token cannot be minted again, since its policy names the zone, so **teardown skips the Worker**
   with a line pointing at `docs/setup.md` 9.9, rather than minting a wider token (D190, 1).

## D197: What E0.10-T03-S01 settled

**The architect, 2026-12-13**, merging PR #116 (E0.10-T03-S01, the `ses` and `deploy` stages,
card #111, merged as bedadc3), whose calls D190 (3) and D191 to D194 settled before it opened.
Terry MAY overrule the rest.

- **`deploy.yml` takes `workflow_dispatch`, and its `deploy` job's first step fails any ref but
  `main`**; the boundary stays each role's trust of `main`'s `sub` (D50), and the step is an early,
  plain failure. **`main`'s concurrency group is unchanged**, and a run on any other ref gets a
  group of its own, so that it can never replace `main`'s waiting run.
- **`dispatched_at` is cleared only when GitHub refuses the dispatch with a 4xx**, so that a timeout
  or a dropped connection never leads to a second deploy; **the run search never takes a run a later
  dispatch replaced** (`superseded_run_id`).
- **A deploy run already going, or one that succeeded for the same variable, is taken up** rather
  than dispatched again; a failed run is exit 6, naming its failed job and step.
- **The waits**: the deploy run 45 minutes, SES's domain 30, the API's 401 and the web app's 200 10
  each.
- **Left for the walk**: whether GitHub's default API version answers a dispatch with
  `workflow_run_id`, and whether Clerk lists accepted invitations; **a fork's `main` MUST hold this
  `deploy.yml`**, or the dispatch answers 422.

## D198: Where the command's words point once the guide is rewritten

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S03. Terry MAY overrule it.

- **Every message the command or `scripts/api_cname.py` shows the owner MUST cite a section of the
  new `docs/setup.md` that says what it is cited for**: E0.10-T03-S03 repoints the ones that cite
  the old guide's 5, 6.2 and 9.9, and the tests that pin them; only the strings change.
  `scripts/api_cname.py` is on the deploy's path, and only its `::notice::` text changes.
- **A docstring or comment that cites the old guide's numbers for a step by hand names
  `docs/setup-by-hand.md`** instead of `docs/setup.md`, so that the number it cites is found where it
  points.
- **The new guide keeps sections 1.1 to 1.5 as they are**, so that every citation of them stays true.

## D199: The new guide's shape, and its citations later

**The architect, 2026-12-13**, answering the T03 dev lead on E0.10-T03-S03's review. Terry MAY
overrule it.

1. **The new `docs/setup.md` has five parts**: 1 the steps by hand, 2 the command, 3 what it may
   stop for, 4 "Once the command is done" (the redirect fallbacks, D180; the first sign-in; the
   privacy page, D158; a first watch and scheduled check; more users; Google sign-in and Email
   Routing), and 5 the teardown. Part 4 is added to the epic's four, since those steps follow a
   finished `setup` and are not the command's.
2. **A research note under `docs/research/` is a living reference**, not a record: its links are
   kept true when what they point at moves. `docs/decisions.md` and `docs/runs/` are records, and
   are not rewritten.
3. **`deploy.yml`'s message for the Cloudflare secrets is repointed in E0.10-T03-S03** with the six
   (D198), since it too would send a fork's owner to the wrong place; only its text changes.
4. **When E0.10-T04's PR removes `docs/setup-by-hand.md`** (D161), every docstring and comment that
   cites it drops the section number and names the step it replaces in words, so that the citation
   test passes; T04's plan MUST carry that step.

## D200: Where and how an address is lower-cased

**The architect, 2026-12-14**, answering the T03 dev lead on E0.10-T01-S04 (card #103), which
v0.9's demo step 6 unblocked by proving D164's cause on 2026-12-14. Terry MAY overrule it.

1. **`POST /login` lower-cases the session token's `email` claim right after reading it**, before
   it is compared with the stored address or written, as the epic says, and nowhere else:
   `EmailAddress::new` and the token's parser are unchanged, so that no stored item, nor a v0.6
   watch's `recipients`, is read differently.
2. **It uses Rust's full Unicode `str::to_lowercase`**, which agrees with the setup command's
   Python `str.lower()` on `admin_email`.
3. **No migration is run, and none is read differently**: since `login` already rewrites a stored
   address that differs from the token's, **a user whose stored address has a capital has it
   rewritten in lower case at their next sign-in**, which is what makes every stored address lower
   case (D164). **Terry's own item is already lower case and is unchanged.** Where SES is in its
   sandbox, a user whose verified identity has capitals would then fail D164's way until the lower
   case form is verified, so **the PR MUST say so, and MUST NOT merge until Terry confirms that no
   other user on his instance has a stored address with a capital, or that each such user's lower
   case form is verified in SES.** No agent can read his table (D43, D45). **Terry confirmed it at
   about 9:13am EST on 2026-12-14**: every user in his production Clerk application has a lower
   case address, so every address his instance stored at sign-in is lower case, and the merge
   rewrites none.
4. **The guide's words go in both guides**: `docs/setup.md` 4.5, "More users", and
   `docs/setup-by-hand.md` 6.1 and 8.9 say to verify the lower case form in SES, since
   ItineraryWatch stores an address in lower case; `docs/history-table.md`'s user item says its
   address is lower-cased at sign-in from v0.10.
5. **A v0.6 watch's `recipients` and the admins' item are out of scope**: the admins' item holds
   ids and no address (`docs/history-table.md`).

## D201: T03 ends

**The architect, 2026-12-14.** E0.10-T03's four stories are merged and deployed: E0.10-T03-S01
(#116, card #111), E0.10-T03-S02 (#117, card #112), E0.10-T03-S03 (#118, card #102) and
E0.10-T01-S04 (#119, card #103, merged as 278f84c), their calls D190 to D200. **The setup command
is whole on `main`**: `setup` runs the seven stages, `teardown` undoes them, and `docs/setup.md` is
the guide written around it, with `docs/setup-by-hand.md` kept until the walk. **E0.10-T04, the
walk with Terry (card #113), is next**: it proves the command on a fresh AWS member account, a
throwaway domain, a fork and a create-tokens token that Terry provides, and its plan MUST carry
D199 (4)'s step. Left for the walk, from the stories' PRs: whether a dispatch answers with its run's
id, whether Clerk lists accepted invitations, whether deleting the Worker removes its custom domain,
and the new guide's checks of a fork's `deploy.yml` and of `gh`'s `repo` scope.

## D202: T04 starts

**Terry, 2026-12-14 at about 9:55am EST: "Start T04".** E0.10-T04-S01, the walk (card #113), is run
by a dev lead on the host from [docs/briefs/v0.10-T04.md](briefs/v0.10-T04.md), as v0.9's part 1
was: **Terry talks to the dev lead in its own session**, one step per turn, and runs every step on
his own computer (D116). The architect reviews and merges each gap's PR and the record's.

## D203: The command reads an `aws login` profile

**The architect, 2026-12-14**, on the walk's first gap (E0.10-T04-S01, card #113), found at about
10:37am EST. Terry MAY overrule it.

- **`setup check` stopped with exit 6 at `identity`**: botocore refuses a profile signed in with
  the AWS CLI's `aws login` unless AWS's CRT library is installed, and the walk's profile takes its
  credentials from one. The CLI bundles it; `infra/`'s lock did not. `docs/setup.md` 1.6 allows any
  signed-in profile, so the command did not do what the guide says.
- **`infra/pyproject.toml` pins `botocore[crt]`** at the version it already pins, which adds
  `awscrt` to `uv.lock`, with a test that botocore's CRT can be imported, naming why. **This also
  changes what a deploy installs**, since `deploy.yml` installs from the same lock; nothing a deploy
  runs changes.
- **`docs/setup.md` 1.6 names `aws login` beside `aws sso login`.**

## D204: The first admin's invitation leads to Clerk's own sign-up page

**The architect, 2026-12-15**, on the walk's second gap (E0.10-T04-S01, card #113), found at about
11:20am EST. Terry MAY overrule it. **It corrects the epic's stage 7 and D165**, which gave the
invitation the web app as its redirect.

- **The invitation the command sent could not be accepted.** Clerk's guide says that with a
  `redirect_url` "you must handle the sign-up flow in your code for that page"
  (<https://clerk.com/docs/guides/users/inviting>), and the web app has no sign-up of its own: it
  only sends a visitor to the Account Portal's sign-in, which answered "Couldn't find your account."
- **The invitation carries no `redirect_url`**, so its link opens the Account Portal's sign-up page
  with the address already verified, as that guide says and as v0.9's dashboard invitation did.
  **The redirect fallbacks bring the user to the web app after sign-up, so `docs/setup.md` 4.1 MUST
  be done before 4.2**; the stage's message, its plan's line, 4.2 and
  `docs/research/clerk-setup.md`, whose inference was wrong, say so.
- **Clerk's lists, not the saved `invitation_sent`, decide whether one is sent**: a user with the
  address is made the admin (D191), a pending or accepted invitation means none is sent, and
  otherwise one is, so that a revoked or lapsed one can be replaced. **Where `invitation_sent` is
  saved and a list comes back full, the stage says the invitation was already sent and finishes**,
  rather than refusing (D191, 2), so that an instance with many users can still be set up again.
- **The invitation is sent with `ignore_existing` true**, since the command has just checked both
  lists itself, and Clerk's documentation does not say whether a revoked invitation counts as an
  existing one.
- **Not chosen**: the web app handling the invitation's ticket, which would add a sign-up form to an
  app that has none on purpose.

## D205: The command deletes its own expired tokens

**The architect, 2026-12-15**, on the walk's third gap (E0.10-T04-S01, card #113), found at about
12:10pm EST. Terry MAY overrule it.

- **Cloudflare's token list leaves out expired tokens unless asked**, with `include_expired`, so
  the lookup and setup tokens of an earlier run (D181) stayed behind, dead but listed, and a
  teardown would have left them too, against D170.
- **Wherever the command deletes its own tokens by name, and in the teardown step's `state()`, it
  asks for expired ones as well.** The read that finds the deploy's two tokens is unchanged.
- **Cloudflare refusing to delete a token that has already expired MUST NOT stop a setup or a
  teardown**: the command says so in a line naming the token, and carries on, since the token can do
  nothing. `state()` MUST NOT report the step as not done for such a token alone. A refusal for a
  live token stops the command as before. Cloudflare's documentation does not say whether an expired
  token can be deleted, nor how long one stays listed; the walk's teardown shows it.
- **"Refusing" covers any answer that is not a delete**, a 429 or a 502 included, when the token has
  already expired. No answer at all still stops the command. Merged as 08c6bae (PR #122).

## D206: v0.11, "Loose ends", is added before v1.0

**Terry, 2026-12-15 at about 12:15pm EST**, to T04's dev lead, which passed it to the architect:
"Create numbered version epics for all tickets with sane grouping and put them all in backlog." He
then answered "Yes, use it" to this grouping:

- **A new epic, v0.11 "Loose ends"**, card #114, in Backlog, holds cards #55 (what v0.2 left on the
  host) and #100 (the Workers token's Legacy permission, D169).
- **Card #32, "v1.0 Family launch"**, moves to Backlog as it is.
- **Cards #30, #74 and #75 look done**, and completing them is Terry's: #30 is v0.8's placeholder,
  and v0.8 was delivered under epic card #76 (D146); #74 is the API's warming (D129); #75's input
  description was corrected in PR #81.

**v0.11's stories, demo and cap are not laid out**, and it MUST NOT start, until Terry says so (D42).

**Backlog holds epics only** (Terry, later on 2026-12-15: "fold stories into epic cards, backlog
should be epics only"). **A ticket for later MUST be written into its epic card's description, not
made a card of its own in Backlog**; its card is made when the epic's stories are laid out. So the
text of #55 and #100 moves whole into #114, and the two cards are archived, not deleted. **A
document that names card #55 or #100 means that item of #114.**

**#114 also holds two points from PR #121's review** (Terry, 2026-12-15: "yes, add them to #114"):
the command does not notice a changed `admin_email` once the first admin exists, and `status`
reports `deploy` as done after the first admin's invitation is revoked or expires (D204).

## D207: v0.12, "Beautification", is added before v1.0

**Terry, 2026-12-15**: "add a v0.12 which is beauticiation. Need a version where we get all modern
UI/UX stuff taken care of. Clean transitions, no pop/flicker, CSS, using Inter font, fast web load,
etc".

- **v0.12 "Beautification" follows v0.11 and comes before v1.0**, so that the family's first sight
  of the web app is the finished look. Its epic card is #115, in Backlog (D206).
- **It is a heavy pass over the whole customer experience, not a polish of today's pages** (Terry,
  later the same day: "this is a heavy pass to make it a good CX rather than a 1995 MySpace
  experiene"). Its plan MUST be sized for a redesign.
- **It covers what Terry named**: a modern design in CSS, the Inter font, clean transitions, no pop
  or flicker, and a fast load. His "etc" leaves the rest of the list open until it is laid out.
- **Its first step is a clickable mock of the app's real pages, with made-up data** (the architect's
  proposal of design mockups; Terry: "agreed clicakble mock"). **No story that changes the web app
  MAY start until Terry has clicked through the mock and chosen the look.** **The mock is worked
  ahead of v0.11** (Terry, at about 3:25pm EST: "then we'll work the mock").
- **Already settled, and it holds here**: the web app's Content Security Policy allows fonts and
  styles from the app's own origin only, with nothing inline (`web/README.md`), so Inter MUST be
  served by the app itself, never from a font host.
- **Its stories, demo and cap are not laid out**, and it MUST NOT start, until Terry says so (D42).

## D208: v0.12's mock is designed twice, and the architect breaks ties

**Terry, 2026-12-15**, asked for sites whose look they like: "You're my design expert. It's going to
a small audience and anything that's modern with UI/UX modern best practices is plenty for this epic".
To the architect's proposal of one look built by a dev lead, they answered: "Fire up one opus/high and
one fable/medium design agent. Let both work cleanroom and come up with a design set. When they are
done, three of you talk and you are tie breaker". They then added: "all I know is I like Inter and a
lot of whitespace. Rest is up to all yall", and "Use WCAG AAA contrast and big typeface as dad is
87", by which they mean big text.

- **The text MUST be big and its contrast MUST be WCAG AAA**, in light and in dark, in the mock and
  in what v0.12 builds from it. The brief's numbers are the architect's: body text of at least 20px,
  nothing read under 18px, and controls at least 48px tall.
- **Two designers work from one brief, [docs/briefs/v0.12-mock.md](briefs/v0.12-mock.md)**, one at
  Opus/high and one at Fable/medium. **Neither MAY see the other's work, or the architect's own ideas,
  until both have handed over a whole clickable mock.**
- **Then the two designers and the architect compare the designs, and the architect decides what they
  do not agree on.** One mock comes out of it, which Terry clicks through (D207).
- **The designers are the architect's subagents, not dev leads**: the mock is not the app's code, is
  not committed, and never reaches the live site. D118 still holds for everything that is.
- **It has no turn, milestone or plan lease** (the architect's call, which Terry MAY overrule): it
  comes before v0.12 is laid out, and runs on the architect's own lease.
- **The sign-in pages keep Clerk's look in the mock.** Clerk says of its Account Portal that "These
  pages cannot be customized beyond the options provided in the Clerk Dashboard"
  (<https://clerk.com/docs/guides/account-portal/overview>, read on 2026-12-15), and does not list the
  options there. What they are is to be read in the dashboard when the stories are laid out.

## D209: The merged mock, round 1, awaits Terry

**The architect, 2026-12-15**, as the tie-breaker D208 makes it. Each call below is the architect's,
and **Terry has not yet clicked through the mock or chosen the look** (D207).

- **The base is the Opus/high designer's mock**: both designers named it, since it answers "what
  changed" on home, on a watch and on a sailing. The Fable/medium designer's whole-row links, form
  summary of errors, bold times, one-line day headings and safer removal are merged into it.
- **Yellow is the one color that carries meaning: this is news from the last 7 days**, whether
  changed, new or no longer listed, each told apart by its word and icon. Red is for what the reader
  can fix, and for the admin page.
- **A change is shown as "Was" and "Now"**, first on a sailing's page, and whole on a phone's first
  screen.
- **A page that could not check MUST say so where the answer would be, and MUST NOT say "Nothing
  changed" beside it.** Checks that have stopped are said first on home and on every watch. This came
  from swimcoach's architect, whom Terry asked the architect to talk with: "We did a lot of work on
  show actionable stuff, filter 'whatever' info".
- **What is not news folds away**: a watch's full lists, a sailing's earlier changes and its listing
  details. The order of watches never moves with the news.
- **Two things the mock shows that today's API does not give users**: the day each listed sailing
  last changed, and the last day a failing search was read. v0.12's stories MUST add them or drop
  what needs them.
- **Where it is**: a private artifact on Terry's claude.ai account, titled "ItineraryWatch, a
  clickable mock". Its source, notes, rulings and checks are on the host, in
  `/home/ubuntu/.cache/itinerarywatch-mock/` (`final/`, `rulings.md`), and are not committed (D208).
- **Untested**: real phones, screen readers, and any browser but Chromium.

## D210: Terry's walk through the mock, the first five checks

**Terry, 2026-12-15**, clicking through the mock of D209, one check a turn. **They have not yet
chosen the look** (D207).

- **The reader v0.12 is designed for uses a PC only**: "He's 87 and pure PC on big screens", on "27
  inch 2K/1440p monitors at arm distance for a 6 foot tall male". Of text size: "he is good with 12
  point but 14 is some better". Terry is the only user on a phone, and the phone's layout MUST stay
  sound.
- **On a 2560-pixel-wide window the main text is about 24.7px and nothing is under 21px** (the
  architect's numbers), which is at least a printed 14 point on that screen. Type, spacing and page
  width grow together past about 2275 pixels of width. The mock's round 1 kept its text at 20px on
  every PC, by a fault that its check now looks for.
- **"Was" and "Now" on a sailing's page are clear** (Terry: "Yes, it's clear").
- **News stays yellow for 7 days** (Terry: "7 days").
- **An admin MUST be able to make a watch for another user who is not an admin.** Terry, on whether
  their dad could make one alone: "He can probably do it, but allow an admin (meaning me) to add one
  for anothe non-admin user". The architect's reading of it, which the mock's next round shows:
  - **The watch is the other user's**: it is in their watches, its emails go to them, and they can
    change or remove it.
  - **It starts from `/admin`**, with the same form and a choice of the person by email address, and
    nobody chosen at first. A person can be chosen once they have signed in, since ItineraryWatch has
    no record of them before that.
  - **This changes D147, 1 and 2, for this alone**: an admin now sees the other users' addresses,
    where `/admin` was to show no address. Whether an admin also sees, changes or removes another
    user's watches is Terry's to say, and until they do, an admin MUST NOT.
  - **v0.12's stories MUST include its API and the privacy policy's wording**, which says today that
    other users cannot see an account. The API MUST refuse it to anyone but an admin, with the one
    404 (D113).

## D211: An admin sees and changes the watches of users who are not admins

**Terry, 2026-12-15**, asked whether an admin who makes a watch for another user (D210) should then
only add it, or also see and change that user's watches: "See and change". The architect had said
that any admin could then see everyone's watches, and that the privacy policy would have to say so.

- **An admin MAY list the users who are not admins, and MAY see, make, change and remove their
  watches.** This replaces D210's "until they do, an admin MUST NOT", and the parts of D147, 1 and 2,
  that kept users' watches and addresses from an admin. An admin's own list holds only their own
  watches, and no admin sees another admin's.
- **An admin MAY open any sailing those watches list**, which D113's rule for a sailing's history
  would otherwise refuse.
- **To everyone else nothing changes**: a user sees only their own, and the one 404 stands (D113).
- **The choice of person moves out of the form** (the architect's call): `/admin` lists the people,
  a person's page lists their watches and makes a new one, so the page decides whose it is. Every page
  that shows someone else's watch MUST say whose it is.
- **The privacy policy MUST say it before it ships**: that this instance's admins can see and change
  your watches.

## D212: An admin switches to another user and acts as them

**Terry, 2026-12-15**, minutes after D211: "Maybe we can solve this easier", then "Let me switch
users and act as him". **This replaces how D211 is done, and keeps what it allows**: the list of
people with their watches inside `/admin`, and the marking of each page, are dropped.

- **`/admin` lists the users who are not admins, by email address, and an admin switches to one.**
  The app is then what that user sees, on the pages that already exist.
- **A bar on every page MUST say whom the admin is acting as, and MUST offer to stop.** Stopping
  returns to `/admin`, and signing out ends both.
- **What is done while acting is the other user's own**: a watch made, changed or removed is theirs,
  and so are their settings.
- **An admin MUST NOT act as another admin**, and while acting has no more than that user has:
  `/admin` is not shown and its API routes are refused.
- **The admin stays signed in as themselves.** No password or sign-in of the other user's is used,
  and the API MUST check the admin claim on every request made while acting. **The API's log MUST
  say which admin acted as which user, by their ids**, for every such request.
- **The privacy policy MUST say, before it ships, that this instance's admins can act as you**: see
  and change your watches and settings.
- **How the API is told whom the admin acts as, and how long acting lasts, are for the stories'
  design**, when v0.12 is laid out.

## D213: v0.12's look is chosen

**Terry, 2026-12-15**, at the end of the walk through the mock (D210): "this is great for v1.0. I'll
likely have feelings after using it awhile, but plenty godo to send to the presses".

- **The look of v0.12 is the mock's, at its round 2** (D209, as D210 changes it), in light and in
  dark. D207's condition is met: Terry has clicked through the mock and chosen the look.
- **Checks that have stopped are said as the mock says them**: Terry, on whether their dad would
  understand that notice without worrying: "Yes, he'd understand it".
- **Acting as another user (D212) is added to the mock next**, and Terry is to click through that one
  part before its stories are final. Its bar was asked for in their words: "flag on the top that I'm
  acting as another user and let me pop out of that".
- **Terry expects to have changes after using the real app for a while.** Those are work for after
  v0.12, not a reason to hold it.
- **This is the look, not the plan**: v0.12's stories, demo and cap are still to be laid out, and
  MUST NOT start until Terry approves them (D42, D207).

## D214: The person to act as is chosen from a dropdown, searched by substring

**Terry, 2026-12-15**, on trying the switch in the mock (D213): "almost. The act as should be a
dropdown that is searchable by substring". **This changes how D212's `/admin` offers the users, and
nothing else in D212.**

- **`/admin` MUST offer the users who are not admins in one dropdown, not a list with a button on
  each row.** Typing in it MUST narrow it to the addresses that hold what was typed anywhere in
  them, whatever the case.
- **Choosing a person MUST NOT switch to them by itself**: a button beside the dropdown does, so a
  wrong click costs nothing. This part is the architect's, not Terry's words.
- **Terry approved it in the mock the same day**: "dropdown is perfect". The click-through D213 asks
  for is done, and the whole mock is now the look's reference for v0.12.

## D215: v0.11 comes next, after v0.10's walk and before v0.12

**Terry, 2026-12-16**: "Let's do 0.10 walk then dig into 0.11". The epics go on in order (D42):
v0.10's walk ends first, then v0.11 "Loose ends" (D206) is laid out with Terry, and v0.12's stories
wait for it.

- **v0.11's stories, demo and cap are laid out only once v0.10's walk is done**, and it MUST NOT
  start until Terry approves them (D42, D206).
- **v0.12 is no longer ahead of v0.11**: only its mock was (D207), and the mock is settled (D214).

## D216: The walk ends: the command works, and one time target is missed

**The architect, 2026-12-16**, on the walk's record
([docs/runs/v0.10-setup-in-one-command.md](runs/v0.10-setup-in-one-command.md), PR #123, merged as
681cac2). **E0.10-T04-S01 (card #113) is done.**

- **Five of D170's six criteria are met in full.** The sixth, `teardown`, ran as one command with
  exit 0 and left one thing the setup had made: API Gateway's service-linked role, which no step
  deletes. **That is no reason for another walk**: the role costs nothing, and the guide closes the
  throwaway account.
- **The setup's target is missed**: 47.8 minutes of Terry's time against under 30. **The teardown's
  is not shown met**: 8.5 or 11.4 against under 10, by whether a look at the token list counts.
- **So `docs/setup-by-hand.md` stays** (D161), and the citations D199 (4) names stay with it.
- **D179 (2) is wrong about Terry's own instance**: its two Cloudflare tokens are Account API
  tokens under other names, not User API tokens with the bare names. Nothing of the command's
  behavior changes: it lists User API tokens, and deletes only its own domain's exact names.
- **The record's open points are proposed for v0.11** (D206), which Terry approves when it is laid
  out: the role the teardown leaves, the backup AWS keeps for 35 days, and the guide's wording.
- **v0.10 itself ends only when Terry accepts it** (epic card #104).

## D217: v0.10 is accepted

**Terry, 2026-12-16 at about 1:55pm EST**: "Acceptance is done in localswim". They completed
v0.10's epic card #104 and its twelve story cards themselves.

- **v0.10 "Setup in one command" is accepted as D216 describes it**: the setup's time target missed,
  and one role left by the teardown.
- **The `v0.10` and `v0.10-T04` milestones are removed from `scripts/milestones.json`** in this
  change, and the keeper then stops both (D84, rule 3) and releases T04's lease. T04's dev lead is
  archived.
- **v0.11 "Loose ends" is laid out next** (D215).

## D218: What v0.11 holds, and how it is proved

**Terry, 2026-12-16**, on v0.11's four questions, one at a time.

- **Items 5 to 7 join items 1 to 4** (D206, D216): the role the teardown leaves, `docs/setup.md`'s
  gaps and the teardown's words. "all recommendations accepted", on the architect's recommendation
  to add all three.
- **Both the live site and the setup command leave Cloudflare's Legacy Workers permission.** The
  architect had recommended the live site only, since Cloudflare gives no end date, a new instance's
  first deploy needs more than Workers Editor, and the new permissions take account-owned tokens
  with Wrangler, which the command does not make. Terry: "Move the command too", then "let's rip the
  bandaid off".
- **A second, shorter throwaway walk ends the work on the command**: "Whatever gives you the most
  confidence, I've got time". It leaves out the overnight scheduled check, which nothing in v0.11
  touches, and comes before the live site's new token. **It is also a second try at D170's time
  targets**: if both are met, `docs/setup-by-hand.md` goes (D161, D216).
- **The demo**: "Yes, that demo". The walk; a green deploy of the live site with the new token and
  the old one deleted; and the worktree and branch lists holding only `main` and work in progress.
  The walk follows the corrected guide, so Terry does not read it apart.

## D219: Epic v0.11 is proposed

**The architect, 2026-12-16.** [docs/epics/v0.11.md](epics/v0.11.md), with its plan block, waits for
Terry's approval: six stories in two turns, with a cap of 13.25 hours (D107).

- **Its design calls are in it**, under "The architect's". On approval they replace, for Cloudflare's
  tokens, D168's "Create additional tokens" template, D179 (2)'s and D181's user-owned tokens, and
  D181's reach over every account of the owner's; the tokens' names, lifetimes and guard stay.
- **A probe by Terry comes before E0.11-T01-S01**, since Cloudflare's documentation does not give
  the new permissions' names in its API, nor say whether a token that only makes tokens MAY grant
  what it does not hold.
- **No turn starts until Terry says so.**

## D220: Epic v0.11 is approved

**Terry, 2026-12-16**: "Approve v0.11". This approves [docs/epics/v0.11.md](epics/v0.11.md) and its
plan block as D219 proposed them, with every design call in it.

- **The replacements D219 names take effect with E0.11-T01-S01**: the owner's Cloudflare token and
  the four the command makes become account-owned (D168, D179 (2), D181).
- **v0.11's epic card, #114, MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its six stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.11` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 13.25 hours (D107): the architect adds it to `scripts/milestones.json` once the
  keeper gives the cards' numbers.
- **v0.11's cards** are epic card #114, in In Progress since 2:08pm EST on 2026-12-16, and story
  cards #116 to #121 in Ready For Work: T01 #116 to #118, T02 #119 to #121. The `v0.11` milestone
  counts #116 to #121.
- **No turn starts until Terry says so**, and E0.11-T01-S01 waits for the probe.
- **The probe runs in a session of its own on the host**, "ItineraryWatch v0.11 probe (EC2)", as
  Terry asked; the architect records its results.

## D221: The probe bears v0.11's token design out, and T01 starts

**Terry, 2026-12-16 at about 2:22pm EST**: "probe's done, record the results, acrhive the probe
agent, start T01". The results are in
[docs/research/cloudflare-tokens.md](research/cloudflare-tokens.md); none refutes the epic's
design, so E0.11-T01-S01 MAY start. **The architect's calls on them, which Terry MAY overrule:**

- **The command learns its account from `GET /accounts` with the owner's token, and MUST refuse
  anything but exactly one account**, saying which token to make. Cloudflare does not document the
  permission that call takes, so a refusal there MUST say so plainly rather than blame the token.
- **The lookup token holds `Workers Content Read-Only`**, Cloudflare's stated replacement for
  `Workers Scripts Read`, with Account Settings Read, on the one account, and Zone Read on its
  zones.
- **The permission groups are read once, in one request**, and matched by exact name and scope: the
  account's list ignores paging, and the command's reader of pages would read it 1,000 times and
  then refuse.

## D222: v0.11's T01 runs without a lease of its own

**Terry, 2026-12-16 at about 2:35pm EST**, as the keeper relayed it: "Yes, keep it", on "Keep T01
running without its own lease?".

- **T01's plan lease was answered `unsatisfiable`** while the architect's resident `s` lease was
  live (D80), **and its dev lead had already started**, at 2:30pm: the architect did not wait for
  the keeper's GO-AHEAD, which it MUST.
- **The host is size `m` all the same**, as agentspace's keeper read it at 2:31pm, which is what the
  plan asks for, so a restart would have gained nothing.
- **T01 therefore runs under the architect's `s` lease, which MUST NOT be released until T01's
  stories are merged**, and which the keeper renews before 12:44pm EST on 2026-12-17 if it is still
  needed. **This is for T01 only**: T02 takes a plan lease (AGENTS.md), and no dev lead starts
  before its GO-AHEAD.

## D223: Four calls for v0.11's T01

**The architect, 2026-12-16**, on the T01 dev lead's four proposals, each accepted, two with an
addition. Terry MAY overrule any of them.

1. **A Cloudflare token for another account than the recorded one is refused, with exit 3**, in
   `setup`, `status` and `teardown`, without printing an id. An account-owned token sees one account
   only, so a teardown given the wrong one would find no zone and no token, forget its records and
   leave everything behind. With no account recorded there is nothing to compare.
2. **Where a Clerk user holds `admin_email`, the user decides**: an admin is done, and one who is not
   is not done, and `run` makes it one (D191). **The invitation decides only where there is no such
   user.** An accepted invitation with no user still counts as done, and `run` and `status` MUST say
   that no user holds the address now.
3. **The deploy stage records the address it last settled, `admin_address`**, in the owner's saved
   file and never printed. A run with another address says that the earlier one keeps its admin rights
   or its invitation. **`invitation_sent` and `admin_set_on_existing_user` speak only for that
   address**, and are written anew for a new one. Where a list comes back full, D204's answer holds
   only when the address is the recorded one, or none is recorded; otherwise the stage refuses with
   exit 3, as on a first run.
4. **The teardown gains a first step, `check`**: the AWS account guard, then the Cloudflare token
   asked for and verified, changing nothing. It then has eleven steps.

## D224: Three more calls for v0.11's T01, and what the live site's token falls back to

**The architect, 2026-12-16**, on three calls from S01's review, each accepted as the T01 dev lead
proposed, and on what that review found for E0.11-T02-S02. Terry MAY overrule any of them.

1. **`status` reports a refusal in words and exits 0**, as it does for every stage's error, so D223
   (1)'s exit 3 is `setup`'s and `teardown`'s.
2. **A 401 at `GET /accounts` is refused with exit 3**, saying that Cloudflare does not accept the
   token and which one to make: the probe saw 401 for a rolled and for a deleted token. Any other
   refusal there keeps D221's words and exit 6.
3. **A known gap**: `setup aws` run alone before the `cloudflare` stage ever ran writes the
   certificate's DNS record with no Cloudflare account recorded, so that a teardown given another
   account's token leaves that one record behind. A whole `setup` always records the account first.
4. **Workers Editor MAY not be enough for the live site's deploy.** Cloudflare's reference lists only
   Workers Admin and Workers Scripts Write for starting the assets' upload, which each deploy calls,
   though it lists Editor for the Worker's upload, its `workers.dev` address and its custom domain,
   and its Workers pages say Editor deploys an existing Worker:
   <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/assets/subresources/upload/methods/create/>
   (read 2026-12-16). **So E0.11-T02-S02 tries Editor first, and if that call refuses it, Terry
   changes the same token to Workers Admin** and the deploy is run again. The old token is rolled
   and the Legacy permission kept, as the epic says, only if Admin fails too.

## D225: Only a verified address makes a Clerk user the first admin

**The architect, 2026-12-16**, on an open point from E0.11-T01-S02's review (PR #125), older than
that story. Terry MAY overrule it.

- **The setup command counts a Clerk user as holding `admin_email` only where that address's own
  `verification.status` is `verified`**, and the same for the earlier recorded address (D191, D223).
  The command read the address alone, so anyone with an account who added the owner's address to it,
  unverified, would have been made an admin by the next `setup`. This is read from Clerk's
  specification, not shown against Clerk.
- **A user who holds it unverified is no such user**: the invitation decides, and `run` and `status`
  SHOULD say that a user holds the address unverified.
- **An invitation made by hand without the admin's metadata still counts** (D204): once its user
  signs up, `status` says that they are no admin yet, and the next run makes them one.

## D226: Two small changes join v0.11's cleanup story

**Terry, 2026-12-16**, on the first: "Whatever you recommend", to the architect's question whether
to add it to T02's cleanup story. The second is the architect's call.

- **`rust.yml` MUST take DynamoDB Local from Amazon's public registry**,
  `public.ecr.aws/aws-dynamodb-local/aws-dynamodb-local:3.3.2`, in place of Docker Hub's
  `amazon/dynamodb-local:3.3.2`. On 2026-12-16 Docker Hub refused GitHub's runners from 3:17pm EST
  until 4:14pm or a little later ("too many failed login attempts"); the run started at 4:19pm
  passed. It failed the Rust check before any test ran, on `main` and on two pull requests, #125 and
  #126. Amazon's registry answered for that version with no
  AWS account or credential, so D43 and D45 hold.
- **The teardown's `tokens` step says to delete the owner's Cloudflare token once the teardown is
  done**, not "now": the `clerk-application` step runs after it, and if it fails, the next run asks
  for a token again (PR #126, call 8).
- Both are E0.11-T02-S03's, in one small pull request, apart from its deletes.

## D227: v0.11's T01 is done

**The architect, 2026-12-16.** All three stories are merged and deployed, in the order D220 set:

| Story | Pull request | On `main` |
| --- | --- | --- |
| E0.11-T01-S02, the first admin read from Clerk (#117) | #125 | 11374e3 |
| E0.11-T01-S01, account-owned Cloudflare tokens (#116) | #124 | 4a99640 |
| E0.11-T01-S03, the teardown's words and the guide's gaps (#118) | #126 | 4847c23 |

- **It ran from 2:30pm to 4:45pm EST**, 2 hours 15 minutes against the plan's 150 minutes. The
  `infra` suite holds 2,997 tests.
- **Nothing in it has run against AWS, Cloudflare or Clerk** but the token calls the probe proved
  (D221). The second walk, E0.11-T02-S01, is that proof.
- **One reviewer subagent deleted `rev*` in every session's scratch folder**, not only its own. The
  dev lead found no other session's folder changed, so nothing was lost. **An agent MUST delete
  scratch by its exact path**, which AGENTS.md now says.
- **D222's exception ends with T01**: T02 MUST have its own plan lease, and the architect MUST wait
  for the keeper's go-ahead before starting its dev lead.

## D228: v0.11's T02 is prepared, and starts only once AWS has raised the limit

**Terry, 2026-12-16 at about 5:05pm EST**: "Prepare it now", on T02, the second walk. The brief is
[docs/briefs/v0.11-T02.md](briefs/v0.11-T02.md). **The architect's calls in it, which Terry MAY
overrule:**

- **T02 MUST NOT start until** AWS has raised the new member account's Lambda limit to at least 108,
  Terry has said to start, and the keeper has given its go-ahead on T02's plan lease. The first walk
  held a host through most of a 6-hour wait for AWS.
- **The architect walks Terry through the guide's 1.2 beforehand**, and times it: it counts in the
  setup's active time (D170).
- **The walk's own checks do not count toward D170's targets**: the revoked invitation, `status`, the
  changed `admin_email` and the looks after the teardown. The record gives their minutes apart.
- **The walk's timeline is kept outside `/tmp`**, since the first walk lost its own when the host
  stopped.
- **`docs/setup-by-hand.md`'s removal, if both targets are met, is a pull request of its own.**
- **During the live site's token change nothing else is merged to `main`**, and one more deploy runs
  after the old token is deleted.

## D229: What a mistyped domain leaves behind is the guide's to say, not the command's to clean

**The architect, 2026-12-17**, on a finding of v0.11's second walk. `setup check` was given a
mistyped `domain`, said so clearly, and passed once it was corrected. It had already saved its
values under the wrong name, in `~/.itinerarywatch`, and made an `itinerarywatch-lookup` token named
for it. That token expires after 15 minutes but stays listed, and the right domain's teardown does
not look for either.

- **The command is not changed.** The token is read-only and dead within 15 minutes, and the file
  belongs to no instance. Saving the values before `check` is D167's order, and changing it for
  this would touch every run.
- **`docs/setup.md` 5.3 MUST say that both are deleted by hand** after a run with a mistyped domain:
  the saved file of that name, and the `itinerarywatch-lookup` token of that name on the Account API
  tokens page.
- **It goes in one wording pull request with the walk's other small gaps**: 1.5 names no folder to
  clone into, and 1.7 does not say that its permission is listed under Account & Billing.

## D230: For later, a finished teardown deletes the owner's own Cloudflare token

**Terry, 2026-12-17**, at guide 5.3 of v0.11's second walk, to T02's dev lead, which passed it on:
why can the token's delete not be automated "like everything else"? They asked for the idea to be
kept for a later release. **It is not in v0.11**, it is on the roadmap's list of what MAY come later,
and which epic takes it is Terry's call.

**What a design MUST settle first:**

- **Whether a token can delete itself.** Its permission, Account API Tokens Write, probably allows
  it; nobody has tried it here, and only a run against the real Cloudflare shows it.
- **It is the last act of a teardown that finished in full, `--delete-data` included, and of no
  other run.** A run that stopped partway, or that kept the data table, needs the token again
  (`docs/setup.md` 5.2 and 5.3), and so does each later `setup`.
- **A delete that is refused MUST leave today's line**, which tells the owner to delete it by hand
  (D168), and MUST NOT make a finished teardown fail.

**D229's finding is confirmed**: the mistyped domain's `itinerarywatch-lookup` token was in
Cloudflare's list, expired, and Terry deleted it by hand.

## D231: v0.11's walk missed the setup target, met the teardown's, and the old guide stays

**The architect, 2026-12-17**, on T02's dev lead's question; Terry MAY overrule it. D170's targets
are under 30 minutes of the owner's active time for setup and under 10 for teardown.

- **Setup took 33.3 active minutes as walked: missed**, where v0.10's walk took 47.8. Guide 1.1 is
  counted at Terry's own word, "maybe five seconds", and not at the 8.9 minutes of the session's
  timestamps.
- **Two other ways of counting are in the record, and neither changes the verdict.** Without the
  first watch (guide 4.4) it is 31.7; without the second tries at the two wording gaps too, 29.4. A
  way of counting chosen after the result MUST NOT turn a miss into a pass, and some of the dev
  lead's own commands made steps quicker than the guide alone would.
- **Teardown took 7.7 active minutes: met**, with the setup's Cloudflare token kept for it. With a
  new one made, it would have been about 9.4 to 11.2, and the record says so.
- **So `docs/setup-by-hand.md` stays** (D161, D216, D228), and the citations of it with it. No
  removal pull request is opened in v0.11.

## D232: T02's milestone cap is raised to 8 hours, and v0.11's to 16.75

**Terry, 2026-12-17 at about 12:13pm EST**: "bump up time limits for 0.11/T02 if we think we're
gonna run late". The amounts are the architect's.

- **It would have run late**: T02 had used about 3.9 of its 4.5 hours, with the live site's token
  (S02) and the cleanup (S03) still to do, about 3 hours with their reviews and deploys. Nearly two
  hours went on the walk's second `setup` run, until Terry came back with its output.
- **T02's cap is 8 hours**, to about 4:19pm EST if its clock never pauses. **The epic's is 16.75**:
  T01's 3.75, T02's 8, and the 5 hours of D107 for what Terry provides and the demo.
- **The plan block and the leases are unchanged**: T02's plan lease runs until 7:56pm EST.

## D233: The web app stays on Svelte, and gets `svelte-check` once TypeScript 7.1 is out

**Terry, 2026-12-17**: "stay on Svelte, add it to v0.12's notes", on Preact, an alternative they had
just heard of and wanted weighed. The suggestion came through swimcoach's architect.

- **What spoke for Preact**: TypeScript checks its TSX files by itself, where a `.svelte` component's
  script goes unchecked here, since `svelte-check` did not support TypeScript 7.0 when v0.8 was laid
  out.
- **What decided it**: the gap is small, as a component holds markup and wiring only and its logic is
  in checked `.ts` modules; the nine components are 598 lines, and a move would rewrite them all; and
  the gap is about to close. **`svelte-check` 4.8.1 accepts TypeScript `^7.1.0`**, and npm's newest
  7.1 was the release candidate 7.1.1-rc, both read from npm's registry on 2026-12-17.
- **v0.12 SHOULD add `svelte-check` to the web app's checks** once TypeScript 7.1 is released, with
  the upgrade it needs. It has not been tried here.

## D234: T02's cap is raised again, to 12 hours, and v0.11's to 20.75

**Terry, 2026-12-17 at about 3:47pm EST**: "do we need more time fo T02?", after D232's standing
word to raise it if the turn would run late. The amounts are the architect's.

- **T02 had used 7.46 of its 8 hours**, and S02's first step was with Terry since about 12:34pm EST.
  About 3 hours of work are left: the live site's token, then the cleanup.
- **The architect missed D107's rule**: card #120 stayed In Progress while the turn waited on Terry,
  so the clock ran for about 3.2 hours with no agent working. It MUST sit in Needs Terry for such a
  wait, and the keeper is asked to move it there now. D232's 8 hours would have been enough.
- **T02's cap is 12 hours, and the epic's 20.75**: T01's 3.75, T02's 12, and D107's 5.

## D235: Four old branches are deleted, the useful parts of two saved first

**Terry, 2026-12-17**: "Save, then delete", on the four branches whose work never reached `main`,
which v0.11's cleanup (E0.11-T02-S03) brought to them with the architect's advice on each.

| Branch | What it held | What is kept |
| --- | --- | --- |
| `claude/e0.1-t04-s01-verdict-demo` (dea7fb1) | v0.1's draft verdict on Cloudflare Workers, and a demo page for a Worker that is gone | The draft, as history: [runs/v0.1-reach-draft.md](runs/v0.1-reach-draft.md) |
| `claude/e0.1-t04-s03-more-linters` (ce38c9e) | Linting of workflows, shell scripts and Markdown in CI | The first two, whose job never came another way: [research/workflow-linters.md](research/workflow-linters.md) |
| `claude/e0.1-t04-s02-typescript-7` (70b7e1d) | TypeScript 7 and its linters for the old `backend/` | Nothing. OBE: `backend/` is gone, and `web/` got its own. GitHub keeps the commits with PR #18 |
| `claude/e0.4-t01-s02-cleanups-wip` (a52f1d1) | An early state of PR #38 | Nothing. OBE: PR #38 replaced and corrected it |

- **This replaces D36's "kept, unmerged, on three branches".**
- **The branches MUST NOT be deleted before this is on `main`.**
- **v0.12 SHOULD take up the linting job**, which D30 asked for; it is in v0.12's notes.

## D236: v0.11's T02 is done, and the epic waits only on its demo

**The architect, 2026-12-17.** All three stories are merged, and T02's dev lead is archived, on
Terry's "Archive it".

- **S01, the second walk** (#119): PRs #127, #128 and #129. Setup 33.3 active minutes, missed;
  teardown 7.7, met (D231).
- **S02, the live site's token** (#120): two green deploys with Workers Editor, the old token deleted
  between them; PR #130. A deploy with a changed web file is still to show the upload; if it is
  refused, the same token is changed to Workers Admin (D224).
- **S03, the cleanup** (#121): 13 worktrees, 39 local branches and 6 on GitHub deleted, each first
  proved to be on `main` or decided by Terry (D235); D226's two changes as PR #131; the record as PR
  #132. **Only `main` is left, on the host and on GitHub.**
- **The `v0.11-T02` milestone comes out of `scripts/milestones.json`**, and T02's plan lease is
  released. **v0.11's epic card stays In Progress until Terry accepts the demo** (D218).

## D237: v0.11 is accepted and closed

**Terry, 2026-12-17 at about 5:27pm EST**: "Accept v0.11", after the architect presented its demo
(D218): the throwaway walk and the live site's new token, both seen that day, and the worktree and
branch lists on the host and on GitHub holding only `main`.

- **Accepted with two points known**: the setup's time target was missed and `docs/setup-by-hand.md`
  stays (D231); and a deploy of the live site with a changed web file is still to show that Workers
  Editor can upload it, and if it is refused, the same token is changed to Workers Admin (D224).
- **The `v0.11` milestone comes out of `scripts/milestones.json`**, and epic card #114 leaves In
  Progress. Completing its cards is Terry's.
- **v0.12, "Beautification", is next** (D215): its stories are laid out with Terry, from
  [handoff-v0.12-stories.md](handoff-v0.12-stories.md), and no turn starts until Terry says so.

## D238: v0.12's questions are settled, and T01 is TypeScript 7.1 alone

**Terry, 2026-12-17, from about 5:40 to 5:50pm EST**, one question at a time from
[handoff-v0.12-stories.md](handoff-v0.12-stories.md), each answered with the architect's
recommendation unless it says otherwise.

- **Acting as another user ends with Stop, with signing out, or with closing the tab**, and with
  nothing else: no idle timer. The web app keeps it in the tab's `sessionStorage`, so a new tab, an
  emailed link or a new visit starts as the admin.
- **The daily emails stay plain text, as they are, in v0.12.** An HTML look goes on the roadmap's
  later list.
- **Clerk's sign-in pages keep Clerk's look** (Terry: "Leave Clerk's look"; the architect had
  recommended reading the dashboard's options with Terry). Nothing is set in Clerk's dashboard.
- **The demo**: Terry opens the live app on their 27-inch 1440p screen, in light and dark, goes from
  home to a changed sailing and back with no pop or flicker, acts as a second user to add a watch for
  that user and presses Stop; and the first-load numbers, before and after, are shown beside the epic's
  targets.
- **TypeScript 7.1 is v0.12's T01, alone** (Terry: "Upgrade to TS 7.1 now, use TS 7.x compat
  lintesr, add a blocked crd for eslint", then "Make it T01 of v0.12, all other cards move to
  T02+"). TypeScript 7.1.2 was released on 2026-12-17; `svelte-check` 4.8.1 accepts `^7.1.0`
  (D233). The linters stay the TypeScript 7.x ones of D29, `oxlint` with `oxlint-tsgolint`, and
  Biome, each at its newest release.
- **ESLint stays out of v0.12, in a Blocked card of its own.** D29's card #12 tracked "TypeScript
  7.1 and ESLint"; its first half is now T01's. On 2026-12-17 `typescript-eslint` 8.76.0, published
  that morning, still required TypeScript `>=4.8.4 <6.1.0`, and `eslint-plugin-svelte` needs its
  parser for a component's TypeScript. **The card is #122**, "Add ESLint back beside oxlint (D29)",
  in Blocked, made by the keeper on 2026-12-17: #12 had been archived as OBE on 2026-11-30.

## D239: v0.12's epic is proposed

**The architect, 2026-12-17**: [docs/epics/v0.12.md](epics/v0.12.md), for epic card #115, in four
turns: T01, TypeScript 7.1 and `svelte-check`; T02, the baseline, the design system, the API's new
facts, the workflow linters and acting as another user in the API; T03, every page in the design and
acting in the web app; T04, the numbers after. **Its cap is 16.5 hours** (D107). Its design calls
that are the architect's, each of which Terry MAY overrule, are in the epic: the load targets,
full page loads with CSS's cross-fade, `X-Act-As` and the `USERS` item, the design checks on the host
and not in CI, and E0.12-T02-S02's merge as the live token's last test (D224). **It MUST NOT start
until Terry approves it**, and no turn starts until Terry says so (D149).

## D240: Epic v0.12 is approved

**Terry, 2026-12-17**: "Approve v0.12". This approves [docs/epics/v0.12.md](epics/v0.12.md) and its
plan block as D239 proposed them, with every design call in it.

- **v0.12's epic card, #115, MUST be in In Progress with the epic's description and its one
  `agentspace-plan` block, and its twelve stories MUST have cards in Ready For Work**, made by the
  keeper as Bot (D21). **The `v0.12` milestone starts when the epic card enters In Progress** (D84),
  with a cap of 16.5 hours (D107): the architect adds it to `scripts/milestones.json` once the
  keeper gives the cards' numbers.
- **No turn starts until Terry says so.** T01's dev lead starts only on the keeper's own GO-AHEAD on
  T01's plan lease (D222), and its milestone is added, and its card moved to In Progress, only once
  the dev lead is running and its model and effort are checked (D94).
- **v0.12's cards** are epic card #115, carrying the epic's description and plan block, and story
  cards #123 to #134 in Ready For Work: T01 #123, T02 #124 to #128, T03 #129 to #133, T04 #134. The
  `v0.12` milestone counts #123 to #134.

## D241: The keeper moves an approved epic's card out of Backlog, and v0.12's milestone starts

**Terry, 2026-12-17**: "Can you not move out of backlog? I thought we fixed that", then "Yeah update
docs we good". The docs had said that only Terry moves a card out of Backlog, from the first
handoff's note that Bot is refused with a 403.

- **Bot MAY move a card from Backlog to In Progress on this board**: localswim's card #0618 (its
  commit e05b4c7, 2026-11-28, "Let Bot move Backlog to In Progress on terry-preset boards") allows
  it. The keeper moved #114 that way on 2026-12-16, and #115 at 5:54pm EST on 2026-12-17, with no
  refusal. **Moving a card into Completed is still Terry's alone.**
- **So, once Terry approves an epic, the keeper moves its card to In Progress**, and Terry need not.
- **The `v0.12` milestone starts at 2026-12-17T22:54:13Z**, when #115 entered In Progress, with a cap
  of 16.5 hours and tickets #123 to #134 (D240). **`v0.12-T01` started at 22:53:58Z**, when its dev
  lead, "ItineraryWatch v0.12 T01 dev lead (EC2)", started, checked at Opus 5.5/high; its cap is 1.5
  hours and its ticket #123.

## D242: `svelte-check` on TypeScript 7.1 takes Svelte's content mapper

**The architect, 2026-12-17**, on the T01 dev lead's question in E0.12-T01-S01 (card #123). Terry
MAY overrule it.

- **`@sveltejs/ts-content-mapper` is added, pinned to 0.2.1**, beside `svelte-check` 4.8.1.
  `svelte-check`'s README, "TypeScript 7 (experimental)", read on npm on 2026-12-17: "TypeScript 7.1
  checks `.svelte` files through a _content mapper_, `@sveltejs/ts-content-mapper`, registered in your
  `tsconfig.json`"; without it `svelte-check` finds no Svelte file in the program. It is MIT, from
  `sveltejs/language-tools`, and its dependencies are already in the tree through `svelte-check`.
  The other route, TypeScript 5 or 6 beside 7 (`--tsgo`), is ruled out by D29.
- **`svelte-check`'s TypeScript 7 mode is labelled experimental upstream**, and that is accepted:
  the components hold markup and wiring only (D120 11), so a difference in its results costs little.
- **The mapper lives in `web/tsconfig.svelte.json`**, which extends `tsconfig.json` and adds the
  components; `tsconfig.json` and `npm run typecheck` stay as they were, since plain `tsc` refuses a
  `contentMappers` entry without `--runExternalCode` (TS18068).
- **`web.yml`'s `svelte-check` step sets `ITINERARYWATCH_INSTANCE` from `instance.example.json`**,
  as its build step does: with no `svelte.config.*`, `svelte-check` loads `vite.config.ts`, which
  needs it. No `svelte.config.ts` is added.

## D243: Three calls for v0.12's T01, and D242 corrected

**The architect, 2026-12-17**, on the T01 dev lead's calls in PR #133 (E0.12-T01-S01, card #123),
each accepted. Terry MAY overrule any of them.

1. **D242 is corrected: the content mapper brings four packages of its own.** Only
   `@sveltejs/load-config` was already in the tree through `svelte-check`; `svelte2tsx`,
   `dedent-js`, `scule` and `vscode-jsonrpc` come in with the mapper. None has an install script, and
   the call stands.
2. **`web/src/svelte-ambient.d.ts` keeps Svelte's `*.svelte` declaration for plain `tsc` and
   oxlint.** `svelte-check` 4.8.1 blanks Svelte's own in `node_modules` on every run, on purpose
   (`removeSvelteAmbientDeclarations`), with no way to turn it off, after which `tsc` and oxlint fail
   on every component import. `tsconfig.svelte.json` leaves the file out, so `svelte-check` still
   refuses an import of a component that does not exist, and the checks MAY run in any order. Not
   chosen: running `svelte-check` last, which still breaks a `tsc` run by hand afterwards, or a
   wrapper that writes into `node_modules`.
3. **`NotFound.svelte` takes `Partial<PageProps>`** and `Privacy.svelte` takes `PageProps`, the
   typing gap `svelte-check` found; no page did anything wrong at run time. The privacy policy's text
   is unchanged.

**This changes `dist/`** (the app's script, `index.html` and `_headers`), only through those two
components, so **PR #133's merge is the live token's last test** (D224, the epic's design calls),
not E0.12-T02-S02's. The architect chose to keep the fix over a cast that would have left `dist/`
unchanged and the two pages unchecked.

## D244: Workers Editor deploys a changed web file; the live token stays as it is

**The architect, 2026-12-17**, on the deploy of PR #133's merge (9fd5d53, E0.12-T01-S01), the live
token's last test (D224, D243).

- **The deploy was green at 6:31pm EST**, run 50182422492: both jobs succeeded, and the web job's
  log ends "The web app was deployed." **The live site then served a new script**,
  `assets/index-CL0pDTXP.js`, 96,043 bytes, answering 200 with its immutable cache rule. The build
  changed the app's script, as PR #133 showed with `instance.example.json`, so a file was uploaded
  with the live site's Workers Editor token.
- **So Workers Editor is enough for the live site's deploy**, assets' upload included, although
  Cloudflare's API reference lists only Workers Admin and the Legacy `Workers Scripts Write` for
  starting it. **D224's fallback is not needed**, and the token is not changed.
- **Still not shown**: that Editor can attach a custom domain not yet attached, or create a Worker,
  which Cloudflare's own page says it cannot. A new instance's token keeps Workers Admin.
- **`web/README.md`'s "What those runs do not show" is out of date**; E0.12-T02-S02, which already
  changes that file's neighbours, MUST bring it up to date and cite this record.

## D245: v0.12's T01 is done; its milestone comes out

**The architect, 2026-12-17**, on Terry's "Archive it". **E0.12-T01-S01 (card #123) is merged and
deployed**: PR #133, 9fd5d53, its deploy the live token's last test (D244).

- **It ran from 5:53pm to about 6:35pm EST**, with the dev lead's subagents as the plan named them.
  Its first push missed one `infra` test that pins `web.yml`, found by CI and fixed in the same PR.
- **The dev lead is archived**, and its worktree and its branch, here and on GitHub, are removed:
  PR #133 was merged, and the worktree's own branch was an ancestor of `main`. **The host holds only
  `main` again** (D235).
- **The `v0.12-T01` milestone comes out of `scripts/milestones.json`**, before the keeper stops it,
  and T01's plan lease is released. **The `v0.12` milestone runs on.** T02 starts only when Terry
  says so.

## D246: How v0.12's load numbers are measured

**The architect, 2026-12-17**, on E0.12-T02-S01's design (card #124), sent by T02's dev lead before
building. Terry MAY overrule any of it.

- **`web/scripts/measure.ts`**, with `playwright-core` pinned in `web/` and the host's Chromium, run
  on the host only. Signed out on the live site (home, the privacy policy, "Not found"); signed in on
  a local build served with `dist/_headers` applied and every unknown path answered with
  `index.html`, as the Worker does, with Clerk's Frontend API and the instance's API faked by
  intercepting the browser's requests, each answer's shape cited and checked by the app's own
  readers in a unit test.
- **A live signed-out load MAY make the calls Clerk's script makes for any anonymous visitor.** No
  agent signs in, sends a credential, or calls Clerk or the API from its own code (D116 stands).
- **The local build's Clerk key is a `pk_live_` key derived at run time from the example's Frontend
  API origin**, so that it takes the production path the live site takes; it is no real key, and
  nothing new is committed.
- **Throttling is Lighthouse's desktop profile as its DevTools method applies it**: 150ms of latency
  and 9,216 Kbps each way, CPU 1x, with the raw values (40ms, 10,240 Kbps) recorded beside them and
  their source. **The warm runs, reached by a link with a warm cache, are throttled the same way**,
  since an unthrottled run against fakes at no latency would flatter the 1.0-second target. A
  faked answer is delayed by the latency where the browser's emulation does not apply to it.
- **Each cell runs 5 times**, with its median, minimum and maximum recorded, so that T04 can tell a
  change from noise. The record is `docs/runs/v0.12-beautification.md`.

## D247: How the API says that checks have stopped

**The architect, 2026-12-17**, on E0.12-T02-S03's design (card #126), sent by T02's dev lead before
building. Terry MAY overrule any of it.

- **The fact is the check item**, `SEARCH#<id>`, `CHECK#<day>`, which a day's check writes whether
  its read worked or failed (D9), so a failing search never looks stopped. **The instance's
  `lastCheckDay` is the newest such day over every distinct search the watches hold, leaving out
  each search of a paused line**, so a paused line never looks stopped. Attempts are not counted.
- **`checksStopped` is true when `lastCheckDay` is before yesterday, by the API's UTC day** (the
  mock's "more than a day old"). A missed run is said from 00:00 UTC the next day. **No check at all
  is not stopped**, with `lastCheckDay` `null`: a new instance, every line paused, or no watches.
- **It is read as `/admin/lines` reads**: the settings, the watches' one `Query`, and each unpaused
  search's latest check, with no scan, no new item and no write; the searches' reads are made
  concurrently, within the request's deadline. Unreadable settings are a 500, as on the admin routes.
- **Both `GET /watches` and `GET /sailings?watch={id}` answer `lastCheckDay` and `checksStopped`**,
  their other keys unchanged, since home and every watch say it first. **They tell a user nothing
  of another user's watches but that date and that flag**, and a test holds it.
- **Per sailing, `changeDays`** (the UTC days of its changes in the last 7 UTC days, newest first,
  from the search's `CHANGE#` items: new, changed and removed) **and `lastChangeDay`** (its newest
  change's day, or `null`), the latter MAY be read from the listing where a test shows the two
  sources agree; **per search, `lastReadDay`**, as `/admin/searches` decides it.

## D248: CI lints the workflows and the shell scripts

**The architect, 2026-12-17**, on E0.12-T02-S04 (card #127), merged as PR #134. Each call is the
dev lead's, accepted; Terry MAY overrule any of them.

- **`.github/workflows/lint-files.yml` is a workflow of its own**, one a concern as the repository
  has them, on `ubuntu-24.04` as `markdown.yml`, `web.yml` and `rust.yml` are. It runs actionlint
  1.7.12 over every tracked workflow and shellcheck 0.12.0 over every tracked shell script, found
  by its extension or its first line's shebang, **each tool a pinned release checked against its
  SHA-256 before it runs**, and each first shown to fail on a planted fault. shellcheck's hash is
  GitHub's digest for the asset, since its release publishes no checksum file.
- **This replaces D30's "`shellcheck`, on `scripts/*.sh`"**: every tracked shell script is linted,
  wherever it is. PowerShell scripts have no linter here.
- **The saved job is no longer kept in [research/workflow-linters.md](research/workflow-linters.md)**,
  which now points to git history for it, so that the workflow is its one copy; this changes D235's
  "What is kept" for that branch.
- **Neither tool found anything** in the 10 workflows and 2 shell scripts of that day.

## D249: The store reads a search's changes from a day on, in one ranged `Query`

**The architect, 2026-12-17**, on three changes to shared crates in E0.12-T02-S03 (card #126). The
first was built before it was asked, against the dev lead's brief, and is accepted on its merits.
Terry MAY overrule any of them.

- **`history::Store::changes_since(search, first)`**: a default method on the history trait that
  filters `changes()`, and in `store`'s `DynamoStore` one consistent, paged `Query` on
  `pk = SEARCH#<id>` with `sk BETWEEN CHANGE#<first day> AND CHANGE$`, `$` being the character after
  `#`, so the range holds exactly the change items from that day on. It feeds `changeDays`'s 7-day
  window. Not chosen: one `Query` a day, 7 a search, or `changes()` filtered, which reads every
  change a search ever had on every page load. Same action on the same table: no IAM change, no new
  item, no write. Its DynamoDB test runs in CI's `rust` job, against DynamoDB Local.
- **`checker::days_searches_of`**, so that a route reuses the one `WATCHES` `Query` it already makes;
  `days_searches` calls it.
- **The per-search reads run on scoped threads, at most 8 at once**, within the request's 20-second
  deadline (D247), so `Api::handle` and `respond` require their handler to be `Sync`.

## D250: Three calls for the design system

**The architect, 2026-12-17**, on E0.12-T02-S02 (card #125), asked by T02's dev lead before its PR.
Terry MAY overrule any of them.

- **"Sign out" stays in the header, after its three links, until E0.12-T03-S04 moves it to
  Settings** (the mock's ruling 8). Taking it out first would leave the live site with no way to
  sign out until then.
- **`look-check.ts` counts every rule on the shell of every page, and on a page T03 has not rebuilt
  it lists that page's own boxes and broken words as not counted**; T03 turns each page's flag on as
  it rebuilds it. WCAG 2.5.5's exception for a link inside a sentence, and the privacy policy's long
  addresses at 200% text, are T03's to settle, the latter in CSS and never by changing the policy's
  words.
- **Inter is the release's whole variable `woff2`**, Inter 4.1, 352,240 bytes, served immutable
  under a name holding its SHA-256's prefix, with `font-display: optional`, so a throttled first
  visit MAY draw in the system font. **Whether to subset it is E0.12-T04-S01's call**, with the
  baseline's and T04's numbers.

## D251: A sailing's last change day prefers the change items in the 7-day window

**The architect, 2026-12-17**, on a finding of E0.12-T02-S03's review (card #126), which D247 made
the condition for reading `lastChangeDay` from the listing. Terry MAY overrule it.

- **The finding**: after a check is cut off between writing a listing with a pending change and
  committing it, the next check that finds no net change retracts the pending change and writes the
  listing with `lastChange` `null` (history's `compare`), though an earlier committed change is
  still stored as a `CHANGE#` item. The listing and the change items then disagree. It is rare: it
  needs a cut-off check.
- **`lastChangeDay` is the newest day in `changeDays` when that is not empty, else the listing's
  `lastChange` day if that is older than the window, else `null`**: a listing day inside the window
  that `changeDays` lacks is a change not yet committed. No read is added, and within the 7-day
  window, all that the pages mark, the two never disagree. **Outside it, after a cut-off check, an
  older change MAY read `null`**, which `crates/README.md` says. Not chosen: reading every change
  item a search has on every page load (what D249 avoided), or changing `compare` in this story.
- **`compare` dropping a committed `lastChange` is a history bug of its own**, card #135 in
  Backlog for later; which epic takes it is Terry's call.

## D252: How the API lets an admin act as another user

**The architect, 2026-12-17**, on E0.12-T02-S05's four questions (card #128), asked before
building, and on the calls its implementer proposed. Each is accepted; Terry MAY overrule any of
them.

- **`USERS`, `USER#<uuid>` is put by a new `AccountStore::list_user`**, one unconditioned `PutItem`
  holding the user's id only, as `ADMINS` holds, called last on every `POST /login`; the next login
  puts right one cut off before it. **It is read by a new `users()`**, one consistent `Query` on
  `pk = USERS`. No IAM change: the API's role already holds both actions on the table.
- **`GET /admin/users` answers `{"users": [{"id", "email"}]}`**, the users who are not admins, sorted
  by address and then id, `private, no-store`, each user's item read concurrently, at most 8 at
  once (D247). A listed user whose item is missing, or who is an admin, is left out; an unreadable
  item is a 500.
- **One check of `X-Act-As` in `Api::respond`**, after routing, the 405 and the preflight: the caller
  MUST hold the admin claim and a user item of their own, and the value MUST be one UUIDv4, of a
  user whose own item exists and is not an admin. **Anything else is the one 404**, a missing or
  refused token with the header included, byte for byte the same as an unknown path's. A doubled
  header, which API Gateway joins with a comma, is malformed.
- **While acting, every route answers as the acted user, and the admin routes, `GET /admin/users`
  among them, and `POST /login` are the one 404**, with nothing written. Every request with the
  header that passes the check adds the admin's id and the acted user's id to its log line, and
  nothing else of either.
- **A leftover user item from a lost race (D108) MAY be acted as by an admin who types its id**: it
  is never in `USERS`, so nothing offers it.
- **CORS allows the header** through `API_CORS_HEADERS` in `infra/itinerarywatch_infra/api.py`, API
  Gateway's CORS configuration and not IAM.
- **Whether a user is an admin comes from their user item's flag, refreshed at sign-in**, so a user
  given the admin claim in Clerk MAY be acted as, and is listed, until they next sign in. Accepted
  at its merge, PR #136: making an admin is Terry's own act, and that sign-in closes the gap.

## D254: Cloudflare's connector, once, to turn off Web Analytics

**Terry, 2026-12-17: "install and overrule D116 in this one case."** It is an exception to D116's
"No agent MAY hold, read, print or ask for the token", and to nothing else.

- **The finding**: E0.12-T02-S01's live runs showed Cloudflare adding its Web Analytics script,
  `static.cloudflareinsights.com/beacon.min.js`, to every page the site serves a browser, and the
  site's CSP refusing it, so it collects nothing and logs a refusal on every page load.
- **Terry chose to turn Web Analytics off**, keeping the CSP strict, over allowing the script in
  it.
- **Cloudflare's own plugin and its connector are installed for this one change**: the architect
  MAY use it to turn off Web Analytics, or its automatic setup, for `itinerarywatch.com`, and to
  check that the script is gone. **No other Cloudflare setting MAY be read or changed through it**,
  and no dev lead or subagent MAY use it.
- **D116 holds again once the change is checked**: the architect asks Terry to remove the
  connector, and no agent MAY use it in the meantime.
- **Done, 2026-12-17**: the zone's Real User Monitoring setting was turned off, the zone's Web
  Analytics site then read disabled, and pages fetched as a browser no longer carried the script.
  The account's other Web Analytics sites were left as they were.
- **Terry disconnected and removed the connector the same day, and D116 holds again.**

## D253: How the measuring tool fakes the network, changed from D246

**The architect, 2026-12-17**, at E0.12-T02-S01's merge (PR #137, card #124). Two changes to D246's
method, both proved in the run record, `docs/runs/v0.12-beautification.md`. Terry MAY overrule
them.

- **The tool intercepts requests with the Chrome DevTools Protocol's `Fetch` domain, not
  Playwright's `page.route`.** In playwright-core 1.66.0, a page with any route has every CORS
  preflight answered with a 204 by Playwright itself, which no handler sees, so the fakes could
  neither answer nor delay them. The record shows a preflight reaching the fake and being held
  back.
- **Each fake answer, preflights included, is held back by the tool: 150ms, plus its bytes at
  9,216 Kbps.** Chrome's network throttling does not reach an answer the `Fetch` domain fulfils;
  the record shows the same 2 MiB answer taking 1,935ms served and 28ms fulfilled, on Chromium
  160.0.8195.19. **A later Chrome MUST be checked the same way before its numbers are compared.**
- **The tool cannot see a font swap**: it reads the computed `font-family`, which a late font does
  not change. **E0.12-T04-S01 MUST measure it another way** once Inter is served.
- **The baseline**: the load targets are met for LCP and missed for CLS and replaced text, and the
  font target cannot be met until Inter is served. **The warm 1.0s target has about 0.2s to
  spare** once a page draws nothing until its session is known, which T03 designs around.

## D255: v0.12's T02 is done and closed

**The architect, 2026-12-17**, with Terry's word to archive its dev lead and end its milestone.

- **All five stories are merged and deployed**: S04 as PR #134 (b21bf5b), S03 as #135 (a82bec5),
  S05 as #136 (08a1cfe), S01 as #137 (a8351e3) and S02 as #138 (ff3cc34), their calls D246 to D253.
  Cards #124 to #128 are in Ready For Review.
- **S02's deploy, the first to change the site's look, was green**: the live site serves its
  stylesheet and `fonts/InterVariable-693b77d4f32ee9b8.woff2`, 352,240 bytes and byte for byte
  Inter 4.1's release, both `public, max-age=31536000, immutable`, under the same Content Security
  Policy.
- **T02's dev lead is archived**, its worktree, branches and build directories removed, and
  `v0.12-T02` is out of `scripts/milestones.json` and stopped.
- **Terry ended the day at T02's close**: no new work started, and the keeper releases both leases
  once the architect says work has stopped. **T03 starts only when Terry says so.**

## D256: T03's brief, and a link inside a sentence

**The architect, 2026-12-18**, writing `docs/briefs/v0.12-T03.md` on Terry's "Start T03". Terry MAY
overrule it.

- **A link inside a sentence of body text is exempt from the 24px target size**, by WCAG 2.5.5's
  own exception for inline targets. **`look.ts` MUST hold it as one rule with its test**, for every
  page, and never as a page's flag; a link that stands alone, a button and a field are never exempt.
  It settles D250's open point for "Not found" and Admin.
- **Each T03 story turns its pages' `look-check` flag on and runs `measure.ts` on them before its
  PR**, so that T04 starts from what each page measured, not from the baseline alone.
- **A 404 while acting ends acting** in the web app, since the API gives the one 404 for every
  refused act-as request (D252) and the web app cannot tell which.
- **The privacy policy's new words for acting are proposed in the brief**, for Terry's approval,
  which E0.12-T03-S05 waits on (the epic's "What Terry provides").

## D257: How T03 grows the look check

**The architect, 2026-12-18**, on T03's dev lead's questions before its implementers started. Terry
MAY overrule it. T03's dev lead started at 9:39am EST and was checked at Opus 5.5/high.

- **Each story ports into `look.ts` the mock's `check.mjs` rules its own pages draw**, each with its
  planted fault and its test, so that "passes with no finding" means what the mock meant. The dev
  lead assigns each rule to one story; a later story uses it once `main` has it.
- **First, one PR gives each rule its own module and a registration list**, so that stories running
  at once each add their own files and touch the shared list in one line. A page's fake data goes
  in its own fixture where it can, for the same reason.
- **D256's exception for a link inside a sentence is E0.12-T03-S01's.** E0.12-T03-S04 merges after
  S01 if its Admin needs it.
- **Each story adds its own pages, signed in, to `look-check` through `measure-world.ts`**, and
  each page's states are unit tests. Every page in every state is E0.12-T04-S01's.
- **Every `measure.ts` and `look-check` run takes one lock**, so that stories measuring at once do
  not skew one another's numbers.

## D258: Terry approves the privacy policy's words for acting as another user

**Terry, 2026-12-18: "Approve as written"**, of the words in `docs/briefs/v0.12-T03.md` under "The
privacy policy's new words". It is the epic's "What Terry provides" for E0.12-T03-S05.

- **E0.12-T03-S05 MUST put them in exactly as approved**, with the policy's effective date set to
  the day its PR merges. Any change to them needs Terry's approval again.
- **S05 still follows S04** (the epic's merge order).

## D259: Home and a watch read more before they draw

**The architect, 2026-12-18**, on T03's dev lead's questions before E0.12-T03-S01 and S02. Terry MAY
overrule it.

- **Home reads `GET /watches`, then each watch's `GET /sailings?watch=` at once**, and draws whole
  once every row's answer is known (the mock's ruling 7). Whether checks have stopped comes from
  `GET /watches` itself (D247). A failed read of one watch shows on its row alone.
- **A watch's "What changed" shows each change's words**, as the mock does: after
  `GET /sailings?watch=`, `GET /sailings/{id}` for each sailing changed in the last 7 days, at once,
  then one drawing. A history the browser has cached costs no request (D83, D120). A failed read falls
  back to that sailing's link and change days.
- **This is one more round trip before each page's first data**, against D253's thin margin. **S01
  and S02 state their numbers in their PRs.** A warm load over the 1.0s target is brought to Terry
  by T04 or the architect: the ways down change the API, which T03 does not.
- **E0.12-T03-S01 ports the mock's checks of content on the column's edges** into `look.ts`, as its
  own rule with its planted fault and test.

## D260: Settings, Admin and the privacy page, and loading on every page

**The architect, 2026-12-18**, on E0.12-T03-S04's calls (card #132), some built before asking.
Terry MAY overrule any of them.

- **The privacy page keeps "sign-in" whole** with markup around its six occurrences; its text is
  identical, character for character. Admin reads `GET /watches` beside its own reads, at once, for
  whether checks have stopped, and **a failed `GET /watches` drops only that tag**. Settings
  follows the mock's two choices of time zone. The privacy page signed out has no link home, since
  its words would depend on the session. A failed page is the mock's.
- **Four sentences the mock does not hold are accepted**: "You were not signed out", "No search was
  checked.", "That was not saved" followed by the API's words, and a "Sign in" button where the
  sign-in has ended.
- **On every page, a loading state's words are for screen readers only**, visually hidden with
  `role="status"`, and only its shapes are drawn: the epic's "nothing drawn is replaced by other
  words" wins over the mock's visible status line.
- **Each page's loading state MUST hold the height of the first screen it is replaced by**, aiming
  at CLS 0. **The shell's own shift**, seen on "Not found" at 390 pixels, **is E0.12-T03-S01's to
  find and fix**, since every story's numbers carry it.
- **A page whose heading does not depend on the session draws it at once and keeps it in every
  state**, such as "Settings" or "Make a new watch": signed out and a failed page put their words
  under it as its lead, so that the heading is never replaced.

## D261: T03's cap rises to 7 hours

**Terry, 2026-12-18 at about 12:15pm EST: "yes"**, to the architect's proposal to raise T03's cap.

- **`v0.12-T03`'s cap is 7 hours**, from D107's 4.5, and **`v0.12`'s is 19**, from 16.5.
- **Why**: at 2.5 hours, no T03 story had merged and three were still in their first build. The
  architect estimated 6 to 6.5 hours, for three reasons: design calls the mock and the epic left
  open (D257 to D260), the one lock that makes the stories' measurements wait their turn on a
  4-core host (D257), and pages larger than the plan's budget, each with every state the mock shows.
- **The turn's lease, to 9:34pm EST, is unchanged.**

## D262: The shell waits only where the page does

**The architect, 2026-12-18**, on E0.12-T03-S01's calls (card #129). Terry MAY overrule them.

- **The shell's shift came from the session arriving**: the header gained its links, a second row
  on a phone, and pushed the page down. **The header MUST hold its signed-in height before the
  session is known**, and a page that does not depend on the session, such as the privacy policy
  or "Not found", is drawn at once. If that cannot reach CLS 0 in the time S01 has, the shell MAY
  hide the page and footer until the session is known, as S01 built it, with its cost to those
  pages' LCP stated, for E0.12-T04-S01 to take up.
- **`measure.ts` measures what is drawn**: it skips text hidden for screen readers alone (D260), as
  `look-check` does.
- **"Not found" has the mock's one button back**, "Go to your watches" signed in and "Go to the home
  page" otherwise. D256's rule for a link inside a sentence is in `look.ts` all the same.
- **Home says "in the last 7 days"**, since a sailing's change days count back from today (D251),
  and **says no "It will try again tomorrow." when checks have stopped**, since that is not true
  then.
- **Each story measures once, at its end**, since the measuring lock (D257) makes runs wait.
- **A page waits at most 10 seconds for the session**, then is drawn as when Clerk is unavailable,
  so that a Clerk that never answers cannot hide a page and its footer for good.
- **Beside a failed search, the other search is "checked on `<day>`, with no changes" only when it had
  none that day**; otherwise the last words are left out, since they would be untrue.

## D263: A watch's page, its "Saved" note, and a warm load over the target

**The architect, 2026-12-18**, on E0.12-T03-S02's points (card #130). Terry MAY overrule them.

- **A watch's page misses the warm target**: about 1.13 seconds against 1.0, and 2.04 cold, from
  D259's second round of reads, about 12 histories, each with its preflight. **Whether that is the
  live site's number depends on whether Chrome caches an answer the measuring tool fulfils**
  (D253), though the fakes send the real route's `max-age` and the preflight's one-day
  `access-control-max-age`. **S02's review MUST count the warm load's requests and say which it
  is**, and the record states it. D259's single drawing stays; a real miss goes to Terry, since the
  ways down change the API.
- **S02's review settled it: the miss is real.** The recorded warm sample is a watch's page reached
  from home, its first visit in the context, so no history was cached for the live site either; it
  sent 12 history `GET`s and 12 preflights, since a preflight is cached per URL. **D259's second
  stage costs two round trips on a watch's first visit**, not one. The tool's lack of a cache for
  what it fulfils makes only a second visit, and the warm sailing sample, worse than they are live.
- **"Your changes are saved." is shown once** on a watch's page after its form saves, by a one-shot
  flag in `sessionStorage` keyed by the watch, ignored if it does not parse and cleared once shown.
- **The words S02 added are accepted**: the hidden status words, "Sign in to make a watch." and
  "Sign in to change this watch." under the kept heading (D260), the error for a title holding a
  control character, the news heading kept while checks have stopped, and a signed-out or failed
  watch page's heading in place of its title, which is never known then.

## D264: Acting as another user, in the web app

**The architect, 2026-12-18**, on E0.12-T03-S05's calls (card #133). Terry MAY overrule them.

- **When a 404 ends acting, the next page drawn says so once**, from a one-shot flag in
  `sessionStorage`: "You are no longer acting as `<address>`. ItineraryWatch could not find them as
  someone you can act as." The words cover the person being removed and their being made an admin.
- **While acting, the session reads `GET /users/{acted}` at once with `POST /login`**, so acting
  adds no round trip. A login that is not an admin's, or an acted read that answers 404, ends
  acting, and the admin gets their own session. Any other failure of that read keeps acting and
  draws the failed page, whose "Try again" retries it. A visit whose Clerk session has gone ends
  acting, as signing out does (D238).
- **The bar is drawn at once from `sessionStorage`**, so it never moves the page, and is removed if
  the session ends acting; its Stop is the epic's 56px control.
- **`look-check` gives an acting page its state** before it loads, through the Chrome DevTools
  Protocol, on the app's own origin only, for tests alone. The measuring tool's `/admin` lists
  nobody to act as; the acting checks use their own made-up people.
- **A page MUST NOT act for anyone but the person it was drawn for**, found in S05's review: a page
  the browser restores from its back-forward cache reloads, and the API client holds the acting
  state the page was drawn with, sends nothing and reloads the page if `sessionStorage` no longer
  matches it. Otherwise Back after Stop could make a watch in the admin's own account from a form
  drawn for the acted user.
- **A failed `GET /admin/users` keeps Admin's "Act as someone else" heading**, with the note "The
  list of people could not be loaded." and "Try again".

## D265: A sailing's page

**The architect, 2026-12-18**, on E0.12-T03-S03's calls (card #131). Terry MAY overrule them.

- **Left out, since the API does not say them**: "New on" a day, which `GET /sailings/{id}` cannot
  tell from a search's first check; and a failed check or stopped checks, which this route does not
  give and would cost a round trip.
- **"Listed when it was last checked, on" a day is shown** whenever the newest read is before today,
  as the mock does, though that is every morning before the day's check: it is true.
- **A sailing no longer listed and also changed shows "No longer listed" first**, as the bigger news.
  The check that the first "Now" is on a phone's first screen then checks that part instead.
- **The back link is "Your watches"**, to home, in T03. A failed page is the one every T03 page uses
  (D260).
- **A loading state's height is given in `svh`** on every page, the steadiest unit on a phone.
- **A port that loses one of its times shows the time it keeps**, such as "Departs 5:00pm", rather
  than the mock's "No times given", which is kept for a port that has lost both: the mock's words
  were untrue.

## D266: One request carries a watch's changes

**Terry, 2026-12-18: "I like your recommendation -- reduce round trips"**, on D263's finding that a
watch's page, reached from home, misses the warm target, since each changed sailing's history costs
a preflight and a `GET`.

- **`GET /sailings?watch=` gains, for each sailing changed in the last 7 days, what it was and what
  it is now**, enough for the watch's "What changed" in words, so that **the watch's page reads no
  history** and loses D259's second round trip.
- **It is built in T04**, as an API change and the web app's use of it, measured against the
  targets. E0.12-T03-S02 ships as D259 built it until then. The architect writes it into T04's brief
  and the epic, and says its cost in reads.

## D267: v0.12's T03 is done

**The architect, 2026-12-18.** T03 finished at 3:55pm EST, inside its 7-hour cap (D261), with a
stop of about 15 minutes when Terry's spend limit was reached.

- **All five stories are merged and deployed**, each deploy green and its pages checked live: S04
  as PR #140 (f726586), S02 as #141 (a833850), S03 as #142 (caa6c50), S01 as #144 (1f62c5f) and S05
  as #143 (c8faad3), their calls D256 to D266. Cards #129 to #133 go to Ready For Review.
- **Every page is drawn in the design**, and the look check finds nothing on any of them, signed in
  or out, acting or not.
- **On the measuring tool, no page shifts (CLS 0) and no page replaces its text**, in every cell.
  Every load meets its target but one: a watch's page reached from home takes about 1.12s against
  1.0s (D263), which T04 fixes by D266.
- **The privacy policy is live in D258's approved words**, effective 2026-12-18.
- **Terry said "Archive and stop"**: T03's dev lead is archived, its worktree and every story's
  worktree, branch, scratch and lock file are gone from the host, and `v0.12-T03` is out of
  `scripts/milestones.json` and stopped by the keeper.

## D268: T04 is two stories

**Terry, 2026-12-18 at about 4:15pm EST: "start T04"**, after the architect proposed splitting it
in two and raising its cap to about 4.5 hours.

- **E0.12-T04-S01 builds D266**: `GET /sailings?watch={id}` carries, for each sailing changed in
  the last 7 days, what a watch's page says of its changes, and the page reads no history. **Its
  field's shape is the architect's to approve before it is built**, and its PR states the reads it
  adds to each request and how many items they touch for a watch with many changes.
- **E0.12-T04-S02 is the epic's T04-S01 as written**, the numbers after and the last fixes, and
  starts only once S01 is merged, so that its numbers are the shipped app's. **A watch's page MUST
  meet the warm 1.0s target in them**, or the gap comes to the architect.
- **`v0.12-T04`'s cap is 4.5 hours**, its budget of 180 minutes plus 50%, and **`v0.12`'s is
  20.5**, from 19 (D261). The second story needs a card, which the keeper makes.

## D269: A watch's changes, in its sailings

**The architect, 2026-12-18**, approving E0.12-T04-S01's shape for D266 (card #134). Terry MAY
overrule it.

- **Each search's listed sailing in `GET /sailings?watch={id}` gains `changes`**, beside
  `changeDays`: one entry for each of its changes in that search in the same 7 days, newest first,
  each `{day, kind, words}`. `kind` is the change's own (`new`, `changed`, `removed`); `words` is
  `summary::differences` for a changed one, as `GET /sailings/{id}` says it, the itinerary's title
  for a new one, and empty for a removed one or a version not stored.
- **It adds no request**: a changed sailing's latest-version `Query` becomes one bounded `Query`
  for its newest versions back to the oldest a change names (`history::Store::versions_from`). For
  50 listed sailings with 12 changed once each, it reads 62 items, not 50. The API's role holds no
  `BatchGetItem`, and none is added.
- **The web app's reader requires the field**, since `deploy.yml` deploys the API before the web
  app, and a test proves the reader a page already open runs accepts the new answer.
- **The per-listing reads still run one after another** (D249). Running them at once would not
  show on `measure.ts`, which fakes the API, and is **left open for after v0.12**.

## D270: Inter stays whole in v0.12

**The architect, 2026-12-18**, on E0.12-T04-S02's measurements (card #136). Terry MAY overrule it.

- **Inter is served whole, not cut down to the characters the app uses.** Every target is met on
  T04's numbers; a cut needs a tool the repository does not hold; and too narrow a cut would draw a
  port's accented letters in the fallback in the middle of a word.
- **So a first visit on a slow connection draws its page in the system font**, with no swap, since
  Inter is `font-display: optional`, and every visit after draws in Inter. It costs a first visit
  about 52ms to its first paint. **If Terry wants Inter on a first visit, a cut font is a story
  after v0.12.**
- **The look check's new states** (E0.12-T04-S02): a loading state whose heading is not yet known,
  drawn as a shape, needs no `h1` until it loads, as D260 has it, while every loaded page still
  needs its one; and the watch form's "Try again" is drawn under its note, as home's and a watch's
  are, since beside the note it ended 24 pixels short of the column at 390 pixels with 200% text.
- **A sailing page reached by a link takes about 0.82s warm**, from T03's 0.66s, since the watch's
  page no longer reads its history first (D266): still within the 1.0s target.

## D271: The repository's disk ends with its lease, so every release names it

**The architect, 2027-01-01**, on agentspace v1.25's terms, which the keeper reported on for this
project since 6:54am EST and the architect checked with `agentspace guide` and
`agentspace project show`. Terry MAY overrule it.

- **What changed:** a release that does not name a data disk, or a lease that expires, now deletes
  that disk for good. agentspace keeps no backup. The repository has been on
  `itinerarywatch-git-repo` since 2026-12-27.
- **Every release MUST carry `--retain-data-dir itinerarywatch-git-repo`**, a turn's lease included,
  and the keeper MUST renew or release before `expires_at`. AGENTS.md's "Starting and ending work on
  agentspace" holds the lines.
- **Every lease MUST name the host `architect`, its platform and the disk.** A disk's speed is no
  longer a choice, so `iops=` and `mbps=` are gone from the lines.
- **Every agent MUST run `agentspace guide` and read it whole** before it asks for, changes or
  releases a machine, or copies or deletes what is on its disks.
- **What is kept off the host:** code, documents and records are kept by git, and every session MUST
  push as it goes. **Anything else that cannot be made again MUST have a copy off the host.** Build
  output, `node_modules/`, `infra/.venv/`, `cdk.out/` and the pinned tools can be made again, and
  need none.
- **One thing does not meet that yet: the mock's source** (D208, D213), 939 files and 110 MB, v0.12's
  reference for the look. Its only copy is at
  `/data/itinerarywatch-git-repo/from-old-home/itinerarywatch-mock/`; the published page holds the
  mock itself, but not its notes, shots and checks. **Where its second copy goes is Terry's call**,
  since the repository is public (D92) and D208 left it out. Until then only the named release keeps
  it.
- **Builds move to the data disk**, under `/data/itinerarywatch-git-repo/build/` (this changes where
  D73 puts them; the rest of D73 stands). The host was made anew on 2026-12-27 with an 11 GiB boot
  disk, 2.6 GiB of it free, and the main checkout's build came to 8.1 GiB.
