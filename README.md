# ItineraryWatch

ItineraryWatch is a web-based system that monitors the results of itinerary searches on cruise
lines' websites, and emails its users when those results change. It starts with Celebrity Cruises
and Norwegian Cruise Line, and more cruise lines will be added.

## What it does

- **A user registers a watch**: a title of their choosing, and the search URL they would use on
  each cruise line's own site. A watch holds at most one search URL per supported cruise line.
- **ItineraryWatch keeps checking each search's results**, and emails the user when they change:
  - **A new itinerary appears** in the search results.
  - **An itinerary that used to be listed is removed.**
  - **An itinerary that matches the search is changed**, for example its ports, or its time in a
    port.

For example, a user might register this Celebrity search, for 9 to 11 nights or 12 and more,
starting in January 2028, visiting the Caribbean, under a watch titled "Jan 2028 (Caribbean)":

```text
https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD
```

The same watch could also hold a Norwegian search for the same trip.

## Who it is for

ItineraryWatch is open source, under the MIT License, and meant to be self-hosted: each instance is
run by its owner for the people they give accounts to. The first instance is Terry's, for him and
his family. **[docs/setup.md](docs/setup.md) sets up a new instance with one command**,
`uv run itinerarywatch setup`, from a few values and the owner's own AWS, Cloudflare, Clerk and
GitHub sign-ins, after a few steps by hand that it lists, with what each account costs; and
`uv run itinerarywatch teardown` tears it down. The command is proved on Terry's accounts only
(D171). [docs/setup-by-hand.md](docs/setup-by-hand.md), the step-by-step guide it replaces, stays
(D231): it goes only when both of D170's time targets are met (D218), and the setup's was missed in
both walks ([docs/runs/v0.11-loose-ends.md](docs/runs/v0.11-loose-ends.md)).

## Where it stands

ItineraryWatch was started on 2026-11-28 as a clean-room project: everything in this repository is
written fresh, from nothing earlier. [AGENTS.md](AGENTS.md) holds the rules every agent working here
follows, and [docs/decisions.md](docs/decisions.md) its design calls.

ItineraryWatch moved to AWS (D34), and v0.1's Cloudflare Worker, written in TypeScript, was removed
from this repository in E0.2-T02-S03. What is here now:

- **The backend is Rust**, in [crates/](crates/README.md) (D35).
- **The infrastructure is the AWS CDK in Python**, in [infra/](infra/README.md) (D38).
- **The web app is Svelte 5 in TypeScript**, in [web/](web/README.md), served by Cloudflare Workers
  static assets at the instance's domain (D13, D40).
- **Every value that differs between instances and is not a secret is one JSON object**, the
  repository variable `ITINERARYWATCH_INSTANCE`, which the AWS deploy and the web app's build both
  read (D147 6); [infra/README.md](infra/README.md#the-instances-values) lists its keys, and
  [instance.example.json](instance.example.json) holds `example.com` values for the checks and a
  new instance's start.
- **Markdown is linted** by three checks that CI runs, described in
  [docs/markdown-checks.md](docs/markdown-checks.md) (D69).
- **The workflows and the shell scripts are linted** by `actionlint` and `shellcheck`, which CI runs
  as `.github/workflows/lint-files.yml` on every pull request and every push to `main` (D30); a
  finding MUST fail the run. Each tool is a pinned release, checked against its SHA-256 before it
  runs, and the job lints every workflow and shell script that `git ls-files` lists.
  [docs/research/workflow-linters.md](docs/research/workflow-linters.md) says how it came about.
- **Recorded and constructed responses from the cruise lines** are in [fixtures/](fixtures/), kept
  from v0.1 for the Rust readers: [Celebrity](fixtures/celebrity/README.md) and
  [Norwegian](fixtures/norwegian/README.md).

Licensed under the MIT License; see [LICENSE](LICENSE).
