# Roadmap: the epics from v0.1 to v1.0

RFC 2119 keywords; the capitals are load-bearing.

**Status: to be replanned (D36)**, since D34 and D35 moved the backend to AWS and Rust. It was approved by Terry on 2026-11-29 (D19). D18 sets its shape: one epic per version, each
ending with a demo, and D19 numbers them v0.1 to v0.9, then v1.0. This file holds the epics at epic
level only; **an epic's stories MUST NOT be laid out until Terry says so** (docs/handoff-start.md).

## How to read it

- **Each epic MUST end with a demo Terry can watch**, and the epic is done when he has seen it. The
  demo line below says what he sees.
- **Each epic builds on the ones before it**, in the order given. Changing the order is Terry's call.
- **The epics are numbered v0.1 to v0.9, then v1.0** (D19). How an epic added before v1.0 would be
  numbered is not yet decided.
- **Each epic's description is in `docs/epics/`**, once it is written: v0.1's is
  [docs/epics/v0.1.md](epics/v0.1.md).
- **v0.1 is a proof, and its result can change what follows.** If a Worker cannot read the cruise
  lines' searches, the checker moves to AWS (D15) from v0.2 on, and the later epics stay as they are.

## The epics

| Version | Epic | What it delivers | The demo |
|---|---|---|---|
| v0.1 | Reach | The repository's TypeScript skeleton, a Worker deployed to Terry's Cloudflare account, and the proof D15 asks for: whether a Worker can read a Celebrity search and a Norwegian search, and whether it needs Browser Rendering to do so | A deployed Worker fetches Terry's Celebrity example search and a Norwegian search and shows what it read from each, or exactly why it could not |
| v0.2 | Celebrity | The Celebrity adapter: a search URL in, common sailing records out (D5), or a failure (D9) | The adapter reads the Jan 2028 Caribbean search and shows its sailings, among them the Eclipse sailing of 2028-01-17 with every day's port and times matching Celebrity's page |
| v0.3 | History | The D1 database, the sailing history (D10) and its comparison (D11), and checks run on a schedule by Cron Triggers | Scheduled checks of a Celebrity search build a history; a changed, a new and a removed sailing each show as such; a failed check adds nothing |
| v0.4 | Norwegian | The Norwegian adapter, feeding the same history | A Norwegian search's sailings are read, stored and compared alongside Celebrity's |
| v0.5 | Summaries | The notifier: the daily summary per watch (D6), silence on a quiet day (D7), the failure notes and the owner's alert (D9), and the email provider, chosen in this epic | Terry receives a real daily summary for a watch holding both lines; a quiet day sends nothing; a broken search sends him an alert and notes itself in the summary |
| v0.6 | Accounts | The REST API (D13) and sign-in through Clerk (D17): invitations, password and Google login, and watches made, changed and removed through the API | Terry invites a user, who signs in with a password; another signs in with Google; each manages their own watches through the API and cannot see anyone else's |
| v0.7 | Web app | The static Svelte frontend (D13): sign-in, watches, and each sailing's history page, linked from the summaries (D11) | Terry signs in on the web, makes "Jan 2028 (Caribbean)" with both lines' searches, and opens a sailing's history from a link in his summary |
| v0.8 | Owner | The owner's settings and views: which searches are failing and since when, how often the owner is alerted (D9's open question), and the checker's limits on how hard it calls the cruise lines | Terry, as owner, sees a broken search on his own page, changes how often he is alerted, and sees the change take effect |
| v0.9 | Self-hosting | Everything an instance needs as configuration (D3), and setup documentation that names what it requires: a Cloudflare account, a Workers Paid plan if Browser Rendering is needed (D15), and a Clerk account (D17) | A new instance is set up from nothing in a fresh Cloudflare account and a fresh Clerk account by following the documentation alone |
| v1.0 | Family launch | Terry's instance in production, with his family invited and real searches checked daily | A week of real daily summaries reaches Terry's family, and his dad signs in with his password |

## Not in v1.0

These MAY come later, and the v1.0 design SHOULD NOT rule them out:

- **Cruise lines beyond Celebrity and Norwegian** (D2).
- **Open registration** (D3).
- **Seeing a ship swap as a change**, not as a sailing removed and another added (D11's known limit).
- **Making this repository public**, which stays Terry's call.
