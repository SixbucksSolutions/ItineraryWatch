# Reach: can ItineraryWatch read each cruise line?

RFC 2119 keywords; the capitals are load-bearing.

**Status: the AWS verdict is not written yet.** It is written in E0.2-T04-S01's second pull
request, from the runs in [docs/runs/v0.2-probe.md](runs/v0.2-probe.md).

This is the short verdict, per cruise line, on whether ItineraryWatch's backend can read a user's
search from where it runs, with plain requests (D32, D34). It is epic v0.2's deliverable for
E0.2-T04-S01 ([docs/epics/v0.2.md](epics/v0.2.md)). **Each verdict MUST rest on recorded runs**,
cited by number, never on a single read or on memory.

## v0.1, on Cloudflare: history

**v0.1 was aborted in its T04 (D36), and its verdict for Cloudflare Workers was not finished.** Its
draft is kept, unmerged, on the branch `claude/e0.1-t04-s01-verdict-demo` (D36). Its runs are
recorded in [docs/runs/v0.1-plain-fetch.md](runs/v0.1-plain-fetch.md) and
[docs/runs/v0.1-browser-rendering.md](runs/v0.1-browser-rendering.md), and its findings led to the
move to AWS (D34). This file records the verdict on AWS.

## v0.2, on AWS Lambda in us-east-2

**To be filled in E0.2-T04-S01's second pull request.** For each line it MUST say:

- **The verdict**: read, read with a caveat, or not read, from the Lambda function in `us-east-2`.
- **The runs it rests on**, by number in [docs/runs/v0.2-probe.md](runs/v0.2-probe.md), and how
  many of them read the search in the US market.
- **What a later epic MUST watch**, such as a market the line placed a request in, or a sailings
  call that failed.

### Celebrity

**To be filled.**

### Norwegian

**To be filled.**
