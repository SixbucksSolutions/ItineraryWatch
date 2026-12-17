# Reach: can ItineraryWatch read each cruise line?

RFC 2119 keywords; the capitals are load-bearing.

**Status: the AWS verdict is written: a plain request reads both lines from Lambda in `us-east-2`,
with the limits listed below.** It rests on runs 2 to 4 in
[docs/runs/v0.2-probe.md](runs/v0.2-probe.md), made on 2026-11-30 UTC.

This is the short verdict, per cruise line, on whether ItineraryWatch's backend can read a user's
search from where it runs, with plain requests (D32, D34). It is epic v0.2's deliverable for
E0.2-T04-S01 ([docs/epics/v0.2.md](epics/v0.2.md)). **Each verdict MUST rest on recorded runs**,
cited by number, never on a single read or on memory.

## v0.1, on Cloudflare: history

**v0.1 was aborted in its T04 (D36), and its verdict for Cloudflare Workers was not finished.** Its
draft is kept as history in [docs/runs/v0.1-reach-draft.md](runs/v0.1-reach-draft.md) (D235). Its
runs are recorded in [docs/runs/v0.1-plain-fetch.md](runs/v0.1-plain-fetch.md) and
[docs/runs/v0.1-browser-rendering.md](runs/v0.1-browser-rendering.md), and its findings led to the
move to AWS (D34). This file records the verdict on AWS.

## v0.2, on AWS Lambda in us-east-2

**Both lines read with a plain request from the Lambda function `itinerarywatch-probe` in
`us-east-2` (D32, D34).** No Browser Rendering is needed for either. Each verdict rests on runs 2
to 4 of [docs/runs/v0.2-probe.md](runs/v0.2-probe.md), and all 3 read the line's search in the US
market (Celebrity by currency only). Run 1 succeeded but its reports are not recorded, so it is
not counted.

### Celebrity

**Verdict: read, with a caveat.** A plain request read Celebrity's search in runs 2, 3 and 4, each
time as 6 itineraries with HTTP 200, every sailing priced in USD, and a cache `MISS`. The caveat is
that the reader reads no country from Celebrity's answer, and whether the answer states one is not
known, so only the currency is checked (D50). D50 says a later epic SHOULD find the market headers
Celebrity's own scripts use.

### Norwegian

**Verdict: read, with a caveat.** A plain request read Norwegian's search in runs 2, 3 and 4, each
time as 13 itineraries in the US market (`us`) and USD with its filters echoed, with HTTP 200 and 3
of 3 sailings calls read. The caveat is that every answer was a cache `HIT`, which may lag live
changes. No sailings call answered for another market, which D50 required these runs to watch.

## Limits of this evidence

- **Four runs in about 30 minutes**, from one Lambda function in `us-east-2`, on one day
  (2026-11-30 UTC), of which 3 are recorded with reports. A line that refuses later, or from
  another address, would not show here.
- **Celebrity's country is not read from its answers**, and whether they state one is not known.
  Only its currency is checked (D50).
- **Norwegian's answers were all cache hits (`HIT`).** They may be cached answers, not live ones,
  and no `age` was reported.
- **Only one search per line was read**, the same one every time: January 2028, Caribbean, in the
  US market. Other searches, and other markets, were not tried.
- **10 of Norwegian's 13 itineraries have no departure date**, because a probe reads the dates of
  the first 3 only (D23).
