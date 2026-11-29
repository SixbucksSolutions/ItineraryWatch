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
his family.

## Where it stands

ItineraryWatch was started on 2026-11-28 as a clean-room project: everything in this repository is
written fresh, from nothing earlier. [AGENTS.md](AGENTS.md) holds the rules every agent working here
follows, and [docs/decisions.md](docs/decisions.md) its design calls. The backend Worker's skeleton
is in [backend/](backend/README.md).

Licensed under the MIT License; see [LICENSE](LICENSE).

## Linters for workflows, scripts and Markdown

RFC 2119 keywords; the capitals are load-bearing. D30 in [docs/decisions.md](docs/decisions.md)
holds the design. The CI job "Lint workflows, scripts and Markdown" runs all three on each pull
request and each push to `main`, and **a finding MUST fail it**.

| Linter | Reads | Run locally |
| --- | --- | --- |
| `actionlint` 1.7.12, which also runs `shellcheck` on each `run:` step | `.github/workflows/` | `actionlint` |
| `shellcheck` 0.11.0, with its default rules | `scripts/*.sh` | `shellcheck scripts/*.sh` |
| `markdownlint-cli2`, with markdownlint's default rules less those in `.markdownlint-cli2.jsonc` | Every `*.md` file but those `.markdownlint-cli2.jsonc` ignores | `npm run lint:md` |

- **`actionlint` and `shellcheck` are not npm packages.** CI downloads a pinned release of each and
  checks its SHA-256, recorded in `.github/workflows/ci.yml`, before it runs. A new release MUST be
  taken by changing its version and hash together, with the hash read from the release. To run them
  locally, install the same versions from their releases or a package manager; with `shellcheck`
  on your `PATH`, `actionlint` runs it on the workflows' shell.
- **`scripts/*.ps1` is PowerShell, which `shellcheck` cannot read, so it has no linter.**
- **Each `markdownlint` rule turned off or loosened MUST be listed in `.markdownlint-cli2.jsonc`
  with a one-line reason** (D30). Prettier does not format Markdown here (`.prettierignore`), so the
  two never disagree.
- **The deploy workflow does not run them.** They check nothing the Worker ships, and CI runs them
  on the pull request that merges.
