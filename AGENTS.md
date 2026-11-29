# AGENTS.md

RFC 2119 keywords; the capitals are load-bearing.

Guidance for any agent (Claude, Codex, ...) working in this repository. Read it before anything
else.

## What this is

ItineraryWatch is a new project, started on 2026-11-28 as a clean-room start. Nothing it holds
comes from an earlier version of the project.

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

## Writing

- **Every rule in a document MUST use RFC 2119 wording**, and the document MUST say so at the top.
- **Every line, bullet and table cell that is a phrase MUST start with a capital**, except where it
  starts with a number, an identifier, a flag or a path.
