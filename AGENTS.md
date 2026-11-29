# AGENTS.md

RFC 2119 keywords; the capitals are load-bearing.

Guidance for any agent (Claude, Codex, ...) working in this repository. Read it before anything
else.

## What this is

ItineraryWatch is a new project, started on 2026-11-28 as a clean-room start. Nothing it holds
comes from an earlier version of the project.

**ItineraryWatch is a web-based system that watches cruise lines' itinerary searches and emails
its users when the results change** (Terry, 2026-11-29). A user's watch has a title and at most
one search URL per supported cruise line; Celebrity and Norwegian come first, and more follow. A
user is emailed when an itinerary appears in a search's results, when one that was listed is
removed, and when a listed itinerary changes, such as its ports or its time in a port.
[README.md](README.md) says it in full, and [docs/decisions.md](docs/decisions.md) holds the
design calls (D2).

- **The design decisions:** [docs/decisions.md](docs/decisions.md). **Each design call MUST be
  recorded there**, before or with the change that makes it.
- **Where agents run** (D1, D8): **the architect, its dev leads and their subagents MUST run on
  ItineraryWatch's agentspace host**, in `/home/ubuntu/ItineraryWatch`. **One keeper session stays
  on the laptop** for the lease, the mailboxes to agentspace's architect and the board's Bot
  writes, and makes no design calls. An agent on the host that needs one of those asks the keeper,
  through Terry or `SendMessage`; the architect also has its own mailboxes with the keeper (D22).
- **Where it stands:** [docs/handoff-start.md](docs/handoff-start.md), the handoff to its first
  architect from agentspace's. **The first architect MUST read it before anything else but this
  file**, and work through its "Start here" in order.
- **The board:** localswim board `ItineraryWatch`, `0f5ee483-43ae-4600-ab80-bc54f28f87ed`.

## The clean room

**Terry, 2026-11-28: ItineraryWatch is a deliberate clean-room start.**

- **Nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read**, because of the clean-room
  restrictions. That repository is the earlier ItineraryWatch, renamed on 2026-11-28 so that this
  one could take its name.
  - **An agent MUST NOT clone, fetch, browse or search it**, or read its code, history, issues,
    pull requests, wiki, releases or workflow runs, through git, `gh`, the GitHub API, a web page
    or any other route.
  - **An agent MUST NOT ask another agent or tool to read it and report back.** A summary of it is
    reading it.
- **The same holds for anything else left by the earlier project**: a cloud resource, a folder, a
  board, a document or a note that predates this repository. An agent that comes across one MUST
  ignore it, MUST NOT use it as a source for anything written here, and MUST NOT cite it.
- **Every design, spec and line of code here MUST be written from this repository's own documents
  and from what Terry says**, never from the earlier project's.
- **One exception, D24: facts about a cruise line's public API MAY come from Terry**, even where he
  learned them on the earlier project: an endpoint, its method, a header it requires, and the names
  and meaning of its parameters and fields. **The earlier project's code, its structure and its
  design MUST NOT be copied or followed**, and the exception MUST NOT be read as covering anything
  else. An agent working from such a fact writes its own code.

## Writing

- **Every rule in a document MUST use RFC 2119 wording**, and the document MUST say so at the top.
- **Every line, bullet and table cell that is a phrase MUST start with a capital**, except where it
  starts with a number, an identifier, a flag or a path.
